use std::io::Write as _;

use crate::prelude::*;
use crate::*;

pub(crate) fn check_legacy_operation_files(data_dir: &Path) -> Result<(), String> {
    for name in LEGACY_OPERATION_FILES {
        if data_dir.join(name).exists() {
            return Err(format!(
                "legacy operations file {name} is unsupported; back it up and remove it before starting"
            ));
        }
    }
    Ok(())
}

pub(crate) async fn serve(
    data_dir: &Path,
    bind: SocketAddr,
    platform: HostingPlatformConfig,
) -> i32 {
    if let Err(error) = asend_kernel::config::DesktopHttpConfig::default().validate() {
        eprintln!("asend-desktop serve failed: invalid configuration: {error}");
        return 2;
    }
    if !bind.ip().is_loopback() {
        eprintln!("asend-desktop serve requires a loopback --bind address");
        return 2;
    }
    let _data_dir_guard = match DataDir::open_writable(data_dir) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("asend-desktop serve failed: {error}");
            return 1;
        }
    };
    let listener = match TcpListener::bind(bind).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("asend-desktop serve failed: {error}");
            return 1;
        }
    };
    let local = match listener.local_addr() {
        Ok(local) => local,
        Err(error) => {
            eprintln!("asend-desktop serve failed: {error}");
            return 1;
        }
    };
    let token = match random_token() {
        Ok(token) => token,
        Err(error) => {
            eprintln!("asend-desktop serve failed: {error}");
            return 1;
        }
    };
    let allowed_hosts = vec![local.to_string(), format!("localhost:{}", local.port())];
    let allowed_origins = allowed_hosts
        .iter()
        .map(|host| format!("http://{host}"))
        .collect();
    let app = match open_app_with_platform(&_data_dir_guard, platform) {
        Ok(app) => app,
        Err(error) => {
            eprintln!("asend-desktop serve failed: {error}");
            return 1;
        }
    };
    if let Err(error) = check_legacy_operation_files(data_dir) {
        eprintln!("asend-desktop serve failed: {error}");
        return 1;
    }
    if let Err(error) = app.recover_operations() {
        eprintln!("asend-desktop serve failed: {}", error.message);
        return 1;
    }
    if let Err(error) = app.recover_hosting_state() {
        eprintln!("asend-desktop serve failed: {}", error.message);
        return 1;
    }
    if let Err(error) = app.expire_hosting_records() {
        eprintln!("asend-desktop serve failed: {}", error.message);
        return 1;
    }
    let runtime_engine = match NodeRuntime::start(RuntimeConfig::default()) {
        Ok(runtime) => Arc::new(runtime),
        Err(error) => {
            eprintln!("asend-desktop serve failed: runtime start: {error}");
            return 1;
        }
    };
    let state = Arc::new(ServerState {
        data_dir: data_dir.to_path_buf(),
        app,
        runtime_engine,
        token,
        allowed_hosts,
        allowed_origins,
        assistant_lock: Mutex::new(()),
        runtime: Arc::new(TokioMutex::new(RuntimeHost::default())),
        runtime_status: Arc::new(TokioMutex::new(RuntimeStatus::default())),
        pairing_sessions: Arc::new(TokioMutex::new(HashMap::new())),
    });
    println!("asend-desktop listening addr=http://{local}");
    let _ = std::io::stdout().flush();
    let shutdown = tokio::signal::ctrl_c();
    tokio::pin!(shutdown);
    let connection_permits = Arc::new(Semaphore::new(MAX_HTTP_CONNECTIONS));
    let request_permits = Arc::new(Semaphore::new(MAX_HTTP_IN_FLIGHT_REQUESTS));
    let mut connections: JoinSet<()> = JoinSet::new();
    loop {
        while connections.try_join_next().is_some() {}
        tokio::select! {
            _ = &mut shutdown => {
                eprintln!("asend-desktop shutting down");
                break;
            }
            result = listener.accept() => match result {
                Ok((stream, _)) => {
                    let Ok(permit) = connection_permits.clone().try_acquire_owned() else {
                        let stream = stream;
                        let response = api_error(&(
                            503,
                            "SERVER_BUSY",
                            "connection limit reached".to_string(),
                        ));
                        let _ = stream.try_write(response.as_bytes());
                        continue;
                    };
                    connections.spawn(handle_connection(
                        stream,
                        Arc::clone(&state),
                        permit,
                        Arc::clone(&request_permits),
                    ));
                }
                Err(_) => continue,
            },
        }
    }
    drop(listener);
    let mut shutdown_failed = false;
    if let Err(error) = stop_desktop_runtime(&state).await {
        eprintln!("asend-desktop runtime shutdown failed: {error}");
        shutdown_failed = true;
    }
    let drain = async { while connections.join_next().await.is_some() {} };
    if tokio::time::timeout(HTTP_DRAIN_TIMEOUT, drain)
        .await
        .is_err()
    {
        connections.abort_all();
        while connections.join_next().await.is_some() {}
        eprintln!("asend-desktop HTTP drain timed out; aborted");
        shutdown_failed = true;
    }
    if let Err(error) = stop_desktop_runtime(&state).await {
        eprintln!("asend-desktop runtime shutdown failed: {error}");
        shutdown_failed = true;
    }
    if state.runtime_engine.load().lifecycle() != Lifecycle::Stopped {
        if let Err(error) = state.runtime_engine.shutdown(SystemTime::now()).await {
            eprintln!("asend-desktop node runtime shutdown failed: {error}");
            shutdown_failed = true;
        }
    }
    if shutdown_failed {
        1
    } else {
        130
    }
}
