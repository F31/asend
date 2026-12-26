use crate::prelude::*;
use crate::*;

#[derive(Debug, Clone, Default)]
pub(crate) struct RuntimeStatus {
    pub(crate) running: bool,
    pub(crate) listen_addr: Option<String>,
    pub(crate) data_listen_addr: Option<String>,
    pub(crate) endpoint_id: Option<String>,
    pub(crate) domain_id: Option<String>,
    pub(crate) peer_id: Option<String>,
    pub(crate) started_ms: Option<u64>,
    pub(crate) last_error: Option<String>,
}

#[derive(Default)]
pub(crate) struct RuntimeHost {
    pub(crate) starting: bool,
    pub(crate) stop: Option<watch::Sender<bool>>,
    pub(crate) task: Option<tokio::task::JoinHandle<Result<(), String>>>,
    pub(crate) discovery_task: Option<tokio::task::JoinHandle<()>>,
}

pub(crate) async fn runtime_info(state: &ServerState) -> Result<serde_json::Value, ApiFailure> {
    let status = state.runtime_status.lock().await.clone();
    let counts = state
        .app
        .binding_counts(SystemTime::now())
        .map_err(api_failure)?;
    let (trusted, revoked) = (counts.trusted, counts.revoked);
    let identity_present = state.data_dir.join(IDENTITY_CERT_FILE).exists()
        && state.data_dir.join(IDENTITY_KEY_FILE).exists();
    Ok(serde_json::json!({
        "api_version": 1,
        "state": if status.running { "running" } else { "stopped" },
        "running": status.running,
        "listen_addr": status.listen_addr,
        "data_listen_addr": status.data_listen_addr,
        "endpoint_id": status.endpoint_id,
        "domain_id": status.domain_id,
        "peer_id": status.peer_id,
        "started_ms": status.started_ms,
        "last_error": status.last_error,
        "identity_present": identity_present,
        "bindings": { "trusted": trusted, "revoked": revoked },
        "capabilities": {
            "start": true,
            "stop": true,
            "trust": true,
            "revoke": true,
            "listen": true,
            "shutdown": true,
            "file_receive": true,
            "resource_references": true,
        },
    }))
}

pub(crate) async fn rollback_runtime(runtime: Arc<NodeRuntime>, failure: ApiFailure) -> ApiFailure {
    match runtime.shutdown(SystemTime::now()).await {
        Ok(_) => failure,
        Err(error) => (
            500,
            "RUNTIME_SHUTDOWN",
            format!("{} (runtime shutdown failed: {error})", failure.2),
        ),
    }
}

pub(crate) async fn runtime_start_prepare(
    state: &ServerState,
    listen: SocketAddr,
    data_bind: Option<SocketAddr>,
    discover_listen: Option<SocketAddr>,
    domain: [u8; 16],
    peer: [u8; 16],
) -> Result<
    (
        watch::Sender<bool>,
        tokio::task::JoinHandle<Result<(), String>>,
        Option<tokio::task::JoinHandle<()>>,
    ),
    ApiFailure,
> {
    let identity = Arc::new(state.app.identity().map_err(api_failure)?);
    let store = state.app.message_store().map_err(api_failure)?;
    let config = BusinessConfig::from_profile(domain, peer, CAPABILITY_RUNTIME)
        .map_err(|error| (400, "INVALID_RUNTIME", error.to_string()))?;
    let bindings = state.app.binding_snapshot().map_err(api_failure)?;
    let engine = Arc::clone(&state.runtime_engine);
    engine
        .reset_for_start()
        .map_err(|error| (500, "RUNTIME_START", error.to_string()))?;
    let local_addr = match engine.listen(listen).await {
        Ok(addr) => addr,
        Err(error) => {
            return Err(rollback_runtime(engine, (400, "RUNTIME_LISTEN", error.to_string())).await);
        }
    };
    let data_bind = match data_bind {
        Some(addr) => {
            if discover_listen.is_some() && addr.port() != local_addr.port().saturating_add(1) {
                return Err(rollback_runtime(
                    engine.clone(),
                    (
                        400,
                        "RUNTIME_LISTEN",
                        "discover mode requires data port = control port + 1".to_string(),
                    ),
                )
                .await);
            }
            addr
        }
        None if discover_listen.is_some() => {
            let Some(port) = local_addr.port().checked_add(1) else {
                return Err(rollback_runtime(
                    engine.clone(),
                    (
                        400,
                        "RUNTIME_LISTEN",
                        "control port has no adjacent data port".to_string(),
                    ),
                )
                .await);
            };
            SocketAddr::new(local_addr.ip(), port)
        }
        None => SocketAddr::new(listen.ip(), 0),
    };
    let data_listen_addr = match engine.listen_data(data_bind).await {
        Ok(addr) => addr,
        Err(error) => {
            return Err(rollback_runtime(
                engine.clone(),
                (400, "RUNTIME_LISTEN", format!("data listener: {error}")),
            )
            .await);
        }
    };
    let discovery_socket = match discover_listen {
        Some(addr) => match tokio::net::UdpSocket::bind(addr).await {
            Ok(socket) => Some(socket),
            Err(error) => {
                return Err(rollback_runtime(
                    engine.clone(),
                    (
                        400,
                        "RUNTIME_LISTEN",
                        format!("discovery listener: {error}"),
                    ),
                )
                .await);
            }
        },
        None => None,
    };
    if let Err(error) = state.app.transfer_operations() {
        return Err(rollback_runtime(engine.clone(), api_failure(error)).await);
    }
    let local_endpoint = identity.endpoint_id();
    let discovery_responder = if let Some(socket) = discovery_socket {
        let mut hint = [0u8; 16];
        hint.copy_from_slice(&local_endpoint[..16]);
        match DiscoveryResponder::new(hint, local_addr.port(), Some("asend-desktop")) {
            Ok(responder) => Some((socket, responder)),
            Err(error) => {
                return Err(rollback_runtime(
                    engine.clone(),
                    (500, "RUNTIME_START", error.to_string()),
                )
                .await);
            }
        }
    } else {
        None
    };
    let endpoint_id = hex(&identity.endpoint_id());
    if let Err(error) =
        engine.start_data_acceptor(Arc::clone(&identity), bindings.store.revoked().to_vec())
    {
        return Err(
            rollback_runtime(engine.clone(), (500, "RUNTIME_START", error.to_string())).await,
        );
    }
    let local_subject = Subject::new(domain, peer);
    let (stop_tx, stop_rx) = watch::channel(false);
    let status = Arc::clone(&state.runtime_status);
    let started_ms = now_ms();
    {
        let mut current = status.lock().await;
        *current = RuntimeStatus {
            running: true,
            listen_addr: Some(local_addr.to_string()),
            data_listen_addr: Some(data_listen_addr.to_string()),
            endpoint_id: Some(endpoint_id),
            domain_id: Some(hex(&domain)),
            peer_id: Some(hex(&peer)),
            started_ms: Some(started_ms),
            last_error: None,
        };
    }
    let discovery_task = if let Some((socket, mut responder)) = discovery_responder {
        let mut discovery_stop = stop_rx.clone();
        Some(tokio::spawn(async move {
            loop {
                tokio::select! {
                    changed = discovery_stop.changed() => {
                        if changed.is_err() || *discovery_stop.borrow() {
                            break;
                        }
                    }
                    result = responder.respond_once(&socket, SystemTime::now()) => {
                        if result.is_err() {
                            tokio::task::yield_now().await;
                        }
                    }
                }
            }
        }))
    } else {
        None
    };
    let task = tokio::spawn(run_runtime_host(
        engine,
        identity,
        config,
        store,
        state.app.clone(),
        bindings,
        stop_rx,
        local_subject,
        local_endpoint,
        status,
    ));
    Ok((stop_tx, task, discovery_task))
}

pub(crate) async fn runtime_start(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let RuntimeStartRequest {
        listen,
        data_listen: data_bind,
        discover_listen,
        domain,
        peer,
    } = parse_runtime_start(body)?;
    recheck_write_permission(state, token, origin)?;
    {
        let mut host = state.runtime.lock().await;
        if host.stop.is_some() {
            return Err((
                409,
                "RUNTIME_RUNNING",
                "node runtime is already running".to_string(),
            ));
        }
        if host.starting {
            return Err((
                409,
                "RUNTIME_STARTING",
                "node runtime is starting".to_string(),
            ));
        }
        host.starting = true;
    }
    let prepared =
        runtime_start_prepare(state, listen, data_bind, discover_listen, domain, peer).await;
    let mut host = state.runtime.lock().await;
    host.starting = false;
    match prepared {
        Ok((stop, task, discovery_task)) => {
            host.stop = Some(stop);
            host.task = Some(task);
            host.discovery_task = discovery_task;
            drop(host);
            runtime_info(state).await
        }
        Err(failure) => Err(failure),
    }
}

pub(crate) async fn runtime_stop(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    parse_empty_object(body, "INVALID_RUNTIME")?;
    recheck_write_permission(state, token, origin)?;
    let (stop, task, discovery_task) = {
        let mut host = state.runtime.lock().await;
        if host.starting {
            return Err((
                409,
                "RUNTIME_STARTING",
                "runtime is still starting".to_string(),
            ));
        }
        (
            host.stop.take(),
            host.task.take(),
            host.discovery_task.take(),
        )
    };
    if let Some(stop) = stop {
        let _ = stop.send(true);
    }
    let mut exit_failure = None;
    if let Some(mut task) = task {
        let error = match tokio::time::timeout(RUNTIME_STOP_TIMEOUT, &mut task).await {
            Ok(Ok(Ok(()))) => None,
            Ok(Ok(Err(error))) => Some(error),
            Ok(Err(join_error)) => Some(format!("runtime task failed: {join_error}")),
            Err(_) => {
                task.abort();
                let _ = task.await;
                Some("shutdown timeout; runtime aborted".to_string())
            }
        };
        if let Some(error) = error {
            let mut status = state.runtime_status.lock().await;
            status.running = false;
            status.listen_addr = None;
            status.data_listen_addr = None;
            status.last_error = Some(error.clone());
            exit_failure = Some(error);
        }
    }
    if let Some(mut discovery_task) = discovery_task {
        if tokio::time::timeout(DEFAULT_DISCOVERY_DRAIN_TIMEOUT, &mut discovery_task)
            .await
            .is_err()
        {
            discovery_task.abort();
            let _ = discovery_task.await;
            exit_failure = Some("discovery task shutdown timed out; aborted".to_string());
        }
    }
    let mut host = state.runtime.lock().await;
    host.stop = None;
    host.task = None;
    host.discovery_task = None;
    drop(host);
    if let Some(error) = exit_failure {
        return Err((500, "RUNTIME_SHUTDOWN", error));
    }
    runtime_info(state).await
}

pub(crate) async fn runtime_trust(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let (domain, peer, endpoint) = parse_runtime_trust(body)?;
    recheck_write_permission(state, token, origin)?;
    let _host = state.runtime.lock().await;
    if _host.stop.is_some() {
        return Err((
            409,
            "RUNTIME_RUNNING",
            "stop runtime before changing bindings".to_string(),
        ));
    }
    let now = SystemTime::now();
    let bindings = state
        .app
        .trust_device_active(domain, peer, endpoint, now, DEFAULT_TRUST_TTL)
        .map_err(api_failure)?;
    let trusted = bindings.store.entries(now).len();
    let revoked = bindings.store.revoked().len();
    let response = BindingsResponse {
        api_version: 1,
        trusted,
        revoked,
    };
    Ok(serde_json::to_value(response).unwrap_or_default())
}

pub(crate) async fn runtime_revoke(
    state: &ServerState,
    token: &str,
    origin: Option<&str>,
    body: &str,
) -> Result<serde_json::Value, ApiFailure> {
    let endpoint = parse_runtime_revoke_body(body)?;
    recheck_write_permission(state, token, origin)?;
    let _host = state.runtime.lock().await;
    let bindings = state.app.revoke_device(endpoint).map_err(api_failure)?;
    let now = SystemTime::now();
    let trusted = bindings.store.entries(now).len();
    let revoked = bindings.store.revoked().len();
    let response = BindingsResponse {
        api_version: 1,
        trusted,
        revoked,
    };
    Ok(serde_json::to_value(response).unwrap_or_default())
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_runtime_host(
    runtime: Arc<NodeRuntime>,
    identity: Arc<asend_kernel::EndpointIdentity>,
    config: BusinessConfig,
    store: Arc<dyn MessageStore>,
    app: AppService,
    mut bindings: asend_kernel::BindingSnapshot,
    stop: watch::Receiver<bool>,
    local_subject: Subject,
    local_endpoint: [u8; 32],
    status: Arc<TokioMutex<RuntimeStatus>>,
) -> Result<(), String> {
    let policy = ProviderPolicy::default();
    let timeout = runtime.config().shutdown_timeout;
    let mut connections = JoinSet::new();
    let mut last_error = None;
    loop {
        while let Some(finished) = connections.try_join_next() {
            if let Err(error) = finished {
                if !error.is_cancelled() {
                    last_error = Some(error.to_string());
                }
            }
        }
        let revoked = bindings.store.revoked().to_vec();
        let mut stop_rx = stop.clone();
        tokio::select! {
            _ = stop_rx.changed() => break,
            result = runtime.accept_one(
                &policy,
                identity.as_ref(),
                &config,
                None,
                &revoked,
                &mut bindings.store,
                SystemTime::now(),
            ) => match result {
                Ok(connection) => {
                    let hello = connection.peer_hello();
                    let origin = match (
                        hello.domain_id.as_slice().try_into(),
                        hello.peer_id.as_slice().try_into(),
                    ) {
                        (Ok(domain), Ok(peer)) => Subject::new(domain, peer),
                        _ => {
                            last_error = Some("invalid peer subject".to_string());
                            continue;
                        }
                    };
                    connections.spawn(serve_runtime_connection(
                        connection,
                        stop.clone(),
                        store.clone(),
                        Arc::clone(&identity),
                        app.clone(),
                        runtime.context(),
                        local_subject,
                        local_endpoint,
                        origin,
                    ));
                }
                Err(asend_core::business::BusinessError::HandshakeTimeout) => continue,
                Err(error) => {
                    last_error = Some(error.to_string());
                    tokio::time::sleep(DEFAULT_RUNTIME_ERROR_BACKOFF).await;
                }
            }
        }
    }
    let drain = async { while connections.join_next().await.is_some() {} };
    if tokio::time::timeout(timeout, drain).await.is_err() {
        connections.abort_all();
        while connections.join_next().await.is_some() {}
    }
    let mut exit_errors = Vec::new();
    if let Err(error) = app.save_bindings(&mut bindings) {
        exit_errors.push(format!("commit bindings failed: {}", error.message));
    }
    if let Err(error) = runtime.shutdown(SystemTime::now()).await {
        exit_errors.push(format!("runtime shutdown failed: {error}"));
    }
    let mut current = status.lock().await;
    current.running = false;
    current.listen_addr = None;
    current.data_listen_addr = None;
    if exit_errors.is_empty() {
        current.last_error = last_error;
        Ok(())
    } else {
        let error = exit_errors.join("; ");
        current.last_error = Some(match last_error {
            Some(previous) => format!("{previous}; {error}"),
            None => error.clone(),
        });
        Err(error)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn serve_runtime_connection(
    mut connection: BusinessConnection,
    mut shutdown: watch::Receiver<bool>,
    store: Arc<dyn MessageStore>,
    identity: Arc<asend_kernel::EndpointIdentity>,
    app: AppService,
    context: asend_core::runtime::RuntimeContext,
    local_subject: Subject,
    local_endpoint: [u8; 32],
    origin: Subject,
) {
    connection.set_read_timeout(DEFAULT_CONNECTION_READ_TIMEOUT);
    loop {
        let received = tokio::select! {
            _ = shutdown.changed() => break,
            message = connection.receive() => message,
        };
        let message = match received {
            Ok(message) => message,
            Err(_) => break,
        };
        let current_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or(0);
        if let Message::Status(status) = &message {
            let transfer_id: Option<[u8; 16]> = status.transfer_id.as_slice().try_into().ok();
            let reply = match transfer_id {
                Some(transfer_id) => match app
                    .file_status_message(local_subject, local_endpoint, origin, transfer_id)
                    .await
                {
                    Ok(Some(reply)) => reply,
                    _ => Message::State(asend_protocol::State {
                        transfer_id: status.transfer_id.clone(),
                        state: "UNKNOWN".to_string(),
                        route_epoch: 0,
                        reason: Some("STATUS_UNAVAILABLE".to_string()),
                        failed_file_id: None,
                    }),
                },
                None => Message::State(asend_protocol::State {
                    transfer_id: status.transfer_id.clone(),
                    state: "UNKNOWN".to_string(),
                    route_epoch: 0,
                    reason: Some("INVALID_TRANSFER_ID".to_string()),
                    failed_file_id: None,
                }),
            };
            if connection.send(&reply).await.is_err() {
                break;
            }
            continue;
        }
        if let Message::Offer(offer) = message {
            let peer_pin = connection.peer_endpoint_id();
            let endpoint_key: [u8; 16] = peer_pin[..16].try_into().unwrap_or([0u8; 16]);
            let caller =
                match CallerContext::new(CallerKind::Desktop, local_subject, local_endpoint) {
                    Ok(caller) => caller,
                    Err(error) => {
                        eprintln!("asend-desktop file receive failed: {error}");
                        break;
                    }
                };
            let request = ReceiveFileRequest {
                caller,
                local_subject,
                endpoint_key,
                target: origin,
                expected_sender_pin: Some(peer_pin),
                now_ms: current_ms,
            };
            if let Err(error) = app
                .receive_file_from_offer(
                    identity.as_ref(),
                    &mut connection,
                    offer,
                    &context,
                    &request,
                )
                .await
            {
                eprintln!("asend-desktop file receive failed: {error}");
            }
            break;
        }
        if let Message::Resume(resume) = message {
            let peer_pin = connection.peer_endpoint_id();
            let endpoint_key: [u8; 16] = peer_pin[..16].try_into().unwrap_or([0u8; 16]);
            let caller =
                match CallerContext::new(CallerKind::Desktop, local_subject, local_endpoint) {
                    Ok(caller) => caller,
                    Err(error) => {
                        eprintln!("asend-desktop file resume receive failed: {error}");
                        break;
                    }
                };
            let request = ReceiveFileRequest {
                caller,
                local_subject,
                endpoint_key,
                target: origin,
                expected_sender_pin: Some(peer_pin),
                now_ms: current_ms,
            };
            if let Err(error) = app
                .receive_file_from_resume(
                    identity.as_ref(),
                    &mut connection,
                    resume,
                    &context,
                    &request,
                )
                .await
            {
                eprintln!("asend-desktop file resume receive failed: {error}");
            }
            break;
        }
        let relay_candidate = match &message {
            Message::Envelope(envelope)
                if envelope.content_type.starts_with(RELAY_CONTENT_PREFIX) =>
            {
                let kind = envelope
                    .content_type
                    .strip_prefix(RELAY_CONTENT_PREFIX)
                    .unwrap_or("text");
                let text = String::from_utf8(envelope.content.clone()).ok();
                let message_id = envelope.message_id.as_slice().try_into().ok();
                let conversation_id = envelope.conversation_id.as_slice().try_into().ok();
                Some((kind.to_string(), text, message_id, conversation_id))
            }
            _ => None,
        };
        let outcome = app
            .handle_session_message(
                &mut connection,
                message,
                &store,
                local_subject,
                local_endpoint,
                origin,
                current_ms,
            )
            .await;
        match outcome {
            Ok(NodeSessionEvent::Envelope {
                resource_reference, ..
            }) => {
                if let Some(reference) = resource_reference {
                    if let Err(error) = app.associate_file_conversation(
                        reference.transfer_id,
                        reference.conversation_id,
                    ) {
                        eprintln!("asend-desktop file association failed: {error}");
                    }
                }
                if let Some((kind, Some(text), Some(message_id), Some(conversation_id))) =
                    relay_candidate
                {
                    if matches!(kind.as_str(), "text" | "link" | "command") {
                        let _ = app
                            .record_incoming_relay(
                                &kind,
                                &text,
                                message_id,
                                conversation_id,
                                origin,
                                current_ms,
                            )
                            .await;
                    }
                }
            }
            Ok(NodeSessionEvent::Unsupported(_)) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
}

pub(crate) async fn stop_desktop_runtime(state: &ServerState) -> Result<(), String> {
    let (stop, task, discovery_task) = {
        let mut host = state.runtime.lock().await;
        if host.starting {
            return Err("runtime start still in progress".to_string());
        }
        (
            host.stop.take(),
            host.task.take(),
            host.discovery_task.take(),
        )
    };
    let mut errors = Vec::new();
    if let Some(stop) = stop {
        if stop.send(true).is_err() {
            errors.push("runtime already stopped".to_string());
        }
    }
    if let Some(mut task) = task {
        match tokio::time::timeout(RUNTIME_STOP_TIMEOUT, &mut task).await {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(error))) => errors.push(error),
            Ok(Err(join_error)) => errors.push(format!("runtime task failed: {join_error}")),
            Err(_) => {
                task.abort();
                let _ = task.await;
                errors.push("runtime shutdown timed out; aborted".to_string());
            }
        }
    }
    if let Some(mut discovery_task) = discovery_task {
        if tokio::time::timeout(DEFAULT_DISCOVERY_DRAIN_TIMEOUT, &mut discovery_task)
            .await
            .is_err()
        {
            discovery_task.abort();
            let _ = discovery_task.await;
            errors.push("discovery task shutdown timed out; aborted".to_string());
        }
    }
    let mut host = state.runtime.lock().await;
    host.stop = None;
    host.task = None;
    host.discovery_task = None;
    drop(host);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
