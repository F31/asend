#[test]
fn storage_domain_types_do_not_depend_on_sqlite() {
    let types = include_str!("../../asend-kernel/src/domain.rs");
    assert!(!types.contains("rusqlite"));
    assert!(!types.contains("Connection"));
    assert!(!types.contains("PRAGMA"));
    assert!(!types.contains("CREATE TABLE"));
}

#[test]
fn binding_store_is_in_memory_and_repository_owns_versioned_persistence() {
    let authorization = include_str!("../../asend-kernel/src/authorization.rs");
    let repository = include_str!("../src/binding_repository.rs");
    assert!(!authorization.contains("PersistentJson"));
    assert!(!authorization.contains("std::fs"));
    assert!(!authorization.contains("pub fn save("));
    assert!(!authorization.contains("pub fn load("));
    assert!(authorization.contains("BindingStore"));
    assert!(repository.contains("save_checked"));
    assert!(repository.contains("BindingStore"));
    assert!(repository.contains("PersistError::Corrupt"));
}

#[test]
fn adapters_do_not_contain_legacy_schema_migration_paths() {
    let messages = include_str!("../../asend-store-sqlite/src/message_store.rs");
    let files_mod = include_str!("../../asend-store-sqlite/src/file_manager.rs");
    let files_repo = include_str!("../../asend-store-sqlite/src/file_repository.rs");
    let schema = include_str!("../../asend-store-sqlite/src/schema.rs");
    for source in [messages, files_mod, files_repo] {
        assert!(!source.contains("ALTER TABLE"));
        assert!(!source.contains("PRAGMA table_info"));
        assert!(!source.contains("ensure_conversation_columns"));
    }
    assert!(schema.contains("user_version"));
    assert!(schema.contains("TransactionBehavior::Immediate"));
}

fn desktop_source() -> String {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../asend-desktop/src");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("rs"))
        .collect();
    files.sort();
    let mut combined = String::new();
    for path in files {
        combined.push_str(&std::fs::read_to_string(path).unwrap());
        combined.push('\n');
    }
    combined
}

#[test]
fn desktop_operations_use_unified_store_without_network_locks() {
    let app = include_str!("../src/app/mod.rs");
    let operations = include_str!("../src/operations.rs");
    let desktop = desktop_source();
    assert!(app.contains("OperationPort"));
    assert!(app.contains("desktop-operations.json"));
    assert!(operations.contains("OperationRepository"));
    assert!(!desktop.contains("send_lock"));
    assert!(!desktop.contains("file_send_lock"));
    assert!(!desktop.contains("validate_send_ops"));
    assert!(!desktop.contains("validate_group_ops"));
    assert!(!desktop.contains("validate_files_ops"));
    assert!(!desktop.contains("FILES_FILE"));
    assert!(!desktop.contains("SEND_FILE"));
    assert!(!desktop.contains("GROUP_FILE"));
}

#[test]
fn sqlite_stores_use_bounded_writer_and_read_only_queries() {
    let storage = include_str!("../../asend-store-sqlite/src/message_store.rs");
    let io = include_str!("../../asend-store-sqlite/src/sqlite_io.rs");
    let files_mod = include_str!("../../asend-store-sqlite/src/file_manager.rs");
    let files_repo = include_str!("../../asend-store-sqlite/src/file_repository.rs");
    assert!(storage.contains("SqliteWriter"));
    assert!(files_repo.contains("SqliteWriter"));
    assert!(files_repo.contains("SQLITE_OPEN_READ_ONLY"));
    assert!(io.contains("sync_channel::<Job>(capacity)"));
    for source in [storage, files_mod] {
        assert!(!source.contains("Mutex<Connection>"));
        assert!(!source.contains("self.lock()"));
    }
}

#[test]
fn runtime_owns_context_and_single_data_acceptor() {
    let runtime = include_str!("../src/runtime.rs");
    let transfer = include_str!("../src/transfer.rs");
    let group = include_str!("../src/group.rs");
    let connection_io = include_str!("../src/connection_io.rs");
    let data = include_str!("../src/data.rs");
    assert!(runtime.contains("RuntimeContext"));
    assert!(runtime.contains("DataAcceptor"));
    assert!(data.contains("DataRouter"));
    assert!(data.contains("DataAcceptor"));
    assert!(!connection_io.contains("fn direct("));
    assert!(!group.contains("ConnectionIo::direct"));
    assert!(!group.contains("dispatch_fixed_group_scheduled"));
    assert!(!transfer.contains("send_file_transfer_scheduled"));
    assert!(!transfer.contains("receive_file_transfer_scheduled"));
    assert!(!transfer.contains("with_timeouts"));
}

#[test]
fn desktop_http_tracks_connections_and_orders_shutdown() {
    let desktop = desktop_source();
    assert!(desktop.contains("MAX_HTTP_CONNECTIONS"));
    assert!(desktop.contains("MAX_HTTP_IN_FLIGHT_REQUESTS"));
    assert!(desktop.contains("HTTP_REQUEST_TIMEOUT"));
    assert!(desktop.contains("HTTP_DRAIN_TIMEOUT"));
    assert!(desktop.contains("stop_desktop_runtime"));
    assert!(desktop.contains("runtime_start_prepare"));
    assert!(desktop.contains("host.starting"));
    assert!(!desktop.contains("tokio::spawn(handle_connection"));
}

#[test]
fn shared_application_service_owns_authorization_and_adapters_are_thin() {
    let app = include_str!("../src/app/mod.rs");
    let bindings = include_str!("../src/app/bindings.rs");
    let files = include_str!("../src/app/files.rs");
    let messages = include_str!("../src/app/messages.rs");
    let groups = include_str!("../src/app/groups.rs");
    let relay = include_str!("../src/app/relay.rs");
    let notices = include_str!("../src/app/notices.rs");
    let members = include_str!("../src/app/members.rs");
    for needle in [
        "CallerContext",
        "AppErrorKind",
        "AppService",
        "BindingRepository",
        "OperationPort",
        "MessageStoreFactory",
        "TransferFactory",
        "Clock",
        "TargetSelector",
        "TrustPolicy",
    ] {
        assert!(app.contains(needle), "app missing {needle}");
    }
    let query = include_str!("../src/app/query.rs");
    for needle in ["list_groups", "revoke_group_member"] {
        assert!(query.contains(needle), "app query missing {needle}");
    }
    for (name, source, needles) in [
        (
            "bindings",
            bindings,
            &[
                "resolve_target",
                "confirm_pairing",
                "trust_device_active",
                "revoke_device",
            ][..],
        ),
        (
            "files",
            files,
            &[
                "send_file",
                "pause_file",
                "resume_file",
                "recover_operations",
                "receive_file",
            ][..],
        ),
        (
            "messages",
            messages,
            &[
                "create_conversation",
                "send_message",
                "handle_session_message",
            ][..],
        ),
        ("groups", groups, &["send_group"][..]),
        (
            "relay",
            relay,
            &["relay_send", "relay_action", "record_incoming_relay"][..],
        ),
        (
            "notices",
            notices,
            &["publish_notice", "acknowledge_notice", "notice_list_json"][..],
        ),
        (
            "members",
            members,
            &["members_json", "update_member_permission"][..],
        ),
    ] {
        for needle in needles {
            assert!(source.contains(needle), "app {name} missing {needle}");
        }
    }

    let desktop = desktop_source();
    for forbidden in [
        "MessageStore::open",
        "FileManager::open",
        "AppService::from_data_dir",
        "load_runtime_bindings",
        "save_runtime_bindings",
        "load_relay_db",
        "write_relay_db",
        "load_notices",
        "write_notices",
        "load_members",
        "write_members",
        "desktop-notices.json",
        "desktop-members.json",
        "desktop-relay.json",
        "desktop-operations.json",
        "desktop-inbox.json",
    ] {
        assert!(
            !desktop.contains(forbidden),
            "desktop adapter still contains {forbidden}"
        );
    }
    let desktop_compact: String = desktop.split_whitespace().collect();
    for needed in [
        "state.app.send_file",
        "state.app.send_message",
        "state.app.send_group",
        "state.app.pause_file",
        "state.app.resume_file",
        "state.app.relay_send",
        "state.app.publish_notice",
        "state.app.update_member_permission",
        ".handle_session_message(",
        ".receive_file_from_offer(",
    ] {
        assert!(
            desktop_compact.contains(needed),
            "desktop missing app call {needed}"
        );
    }

    let cli = include_str!("../../asend-cli/src/main.rs");
    let file_cli = include_str!("../../asend-cli/src/file_cli.rs");
    let mobile = include_str!("../../asend-mobile/src/lib.rs");
    for (name, source) in [("cli", cli), ("file_cli", file_cli), ("mobile", mobile)] {
        for forbidden in ["MessageStore::open", "AppService::from_data_dir"] {
            assert!(
                !source.contains(forbidden),
                "{name} adapter still contains {forbidden}"
            );
        }
    }
    assert!(!file_cli.contains("FileManager::open"));
    for (name, source) in [("desktop", desktop.as_str()), ("cli", cli)] {
        assert!(
            source.contains("SqliteMessageStoreFactory")
                && source.contains("SqliteTransferFactory"),
            "{name} composition root must create the SQLite adapter"
        );
    }
    assert!(
        mobile.contains("SqliteMessageStoreFactory") && !mobile.contains("SqliteTransferFactory"),
        "mobile composition root is read-only messaging without transfer wiring"
    );
    assert!(!file_cli.contains("load_file_bindings"));
    assert!(!file_cli.contains("resolve_file_trust"));
    assert!(!file_cli.contains("remember_peer"));
    assert!(!cli.contains("dispatch_fixed_group"));
    let cli_compact: String = cli.split_whitespace().collect();
    let file_cli_compact: String = file_cli.split_whitespace().collect();
    for needed in [
        "AppService",
        "send_message",
        "send_group",
        "handle_session_message",
        "save_group",
        "load_group",
        "revoke_group_member",
    ] {
        assert!(
            cli_compact.contains(needed),
            "cli missing app call {needed}"
        );
    }
    for needed in [
        "open_app",
        "send_file",
        "receive_file",
        "prepare_target_binding",
    ] {
        assert!(
            file_cli_compact.contains(needed),
            "file_cli missing app call {needed}"
        );
    }
    assert!(mobile.contains("AppService"));
}

#[test]
fn desktop_is_split_into_modules_with_typed_requests_and_unified_state_persistence() {
    let main = include_str!("../../asend-desktop/src/main.rs");
    assert!(main.lines().count() < 80, "main must only assemble modules");
    for module in [
        "assets",
        "assistant",
        "config",
        "entry",
        "files_api",
        "http",
        "messages_api",
        "notices_api",
        "pairing_api",
        "preferences",
        "projections",
        "relay_api",
        "requests",
        "routes",
        "runtime",
        "server",
        "state",
        "util",
    ] {
        assert!(
            main.contains(&format!("mod {module};")),
            "missing module {module}"
        );
    }
    assert!(!main.contains("async fn serve("));
    assert!(!main.contains("fn handle_connection("));

    let desktop = desktop_source();
    for forbidden in [
        "PersistentJson",
        "PersistError",
        "load_persisted_json",
        "save_persisted_json",
        "parse_json_body",
        "object_body",
        "exact_body_keys",
        "req_hex",
        "hex_string_len",
        "desktop-preferences.json",
        "desktop-assistant.json",
        "desktop-contacts.json",
    ] {
        assert!(
            !desktop.contains(forbidden),
            "desktop still contains direct state/validation path {forbidden}"
        );
    }
    let requests = include_str!("../../asend-desktop/src/requests.rs");
    assert!(requests.contains("deny_unknown_fields"));
    assert!(requests.matches("deny_unknown_fields").count() >= 20);
    assert!(requests.contains("fn parse_request"));
    assert!(requests.contains("struct Hex16"));
    assert!(requests.contains("struct Hex32"));
    assert!(requests.contains("struct ErrorEnvelope"));
    assert!(requests.contains("struct FileSendResponse"));
    assert!(requests.contains("struct GroupSendResponse"));
    assert!(requests.contains("struct MessageSendResponse"));
    assert!(requests.contains("struct QueryParams"));

    let config = include_str!("../../asend-desktop/src/config.rs");
    assert!(config.contains("MAX_HTTP_CONNECTIONS"));
    assert!(config.contains("HTTP_REQUEST_TIMEOUT"));
    assert!(config.contains("ROUTE_SNAPSHOT"));
    let routes = include_str!("../../asend-desktop/src/routes.rs");
    assert!(routes.contains("ROUTE_SNAPSHOT"));
    assert!(routes.contains("ROUTE_FILES_SEND"));
    assert!(routes.contains("handle_connection"));
    assert!(!routes.contains("/api/v1/"));

    for path in [
        "src/app/preferences.rs",
        "src/app/contacts.rs",
        "src/app/assistant.rs",
    ] {
        let source =
            std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
                .unwrap();
        assert!(source.contains("PersistentJson"));
        assert!(source.contains("save_doc") || source.contains("write_notices"));
    }
}

fn workspace_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn cargo_metadata() -> serde_json::Value {
    let output = std::process::Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--offline",
        ])
        .current_dir(workspace_root())
        .output()
        .expect("cargo metadata");
    assert!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("metadata json")
}

fn normal_dependency_names(package: &serde_json::Value) -> Vec<String> {
    package["dependencies"]
        .as_array()
        .expect("dependencies")
        .iter()
        .filter(|dep| dep["kind"].is_null())
        .filter_map(|dep| dep["name"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn dependency_graph_keeps_sqlite_adapter_separate_from_core() {
    let metadata = cargo_metadata();
    let packages = metadata["packages"].as_array().expect("packages");
    let find = |name: &str| {
        packages
            .iter()
            .find(|package| package["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("missing workspace package {name}"))
    };

    let core = normal_dependency_names(find("asend-core"));
    assert!(
        !core.iter().any(|name| name == "rusqlite"),
        "asend-core must not depend on rusqlite: {core:?}"
    );
    assert!(
        !core.iter().any(|name| name == "asend-store-sqlite"),
        "asend-core must not depend on the SQLite adapter"
    );
    for dependency in ["asend-protocol", "asend-kernel"] {
        assert!(
            core.iter().any(|name| name == dependency),
            "asend-core must depend on {dependency}: {core:?}"
        );
    }

    let adapter = find("asend-store-sqlite");
    let adapter_deps = normal_dependency_names(adapter);
    assert!(adapter_deps.iter().any(|name| name == "asend-core"));
    assert!(adapter_deps.iter().any(|name| name == "rusqlite"));
    for dependency in ["asend-protocol", "asend-kernel"] {
        assert!(
            adapter_deps.iter().any(|name| name == dependency),
            "SQLite adapter must depend on {dependency}: {adapter_deps:?}"
        );
    }

    for name in ["asend-cli", "asend-desktop", "asend-mobile", "asend-bench"] {
        let deps = normal_dependency_names(find(name));
        assert!(
            deps.iter().any(|dep| dep == "asend-store-sqlite"),
            "{name} must compose the SQLite adapter at its entry point: {deps:?}"
        );
        assert!(
            !deps.iter().any(|dep| dep == "rusqlite"),
            "{name} must not depend on rusqlite directly: {deps:?}"
        );
    }
}

fn walk_rust_sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk_rust_sources(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn core_domain_application_and_runtime_have_no_sqlite_or_sql_strings() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    walk_rust_sources(&src, &mut files);
    assert!(!files.is_empty());
    for path in files {
        let source = std::fs::read_to_string(&path).unwrap();
        for forbidden in [
            "rusqlite",
            "StorageError::Sqlite",
            "Sqlite(",
            "PRAGMA",
            "CREATE TABLE",
            "SELECT ",
            "INSERT ",
            "UPDATE ",
            "DELETE ",
            "unchecked_transaction",
            "TransactionBehavior",
            "SqliteWriter",
            "SqliteReader",
            "SqliteQueueError",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains SQLite implementation detail {forbidden:?}",
                path.display()
            );
        }
    }
}

#[test]
fn sqlite_adapter_crate_owns_schema_sql_and_bounded_io() {
    let adapter = workspace_root().join("crates/asend-store-sqlite/src");
    let mut files = Vec::new();
    walk_rust_sources(&adapter, &mut files);
    assert!(!files.is_empty(), "missing SQLite adapter crate sources");
    let combined: String = files
        .iter()
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    for needle in [
        "rusqlite",
        "PRAGMA",
        "CREATE TABLE",
        "SqliteWriter",
        "SQLITE_OPEN_READ_ONLY",
    ] {
        assert!(
            combined.contains(needle),
            "SQLite adapter missing {needle:?}"
        );
    }
}

#[test]
fn ports_are_split_by_consumer_and_implemented_by_the_sqlite_adapter_crate() {
    let storage_ports = include_str!("../../asend-kernel/src/ports.rs");
    for needle in [
        "ConversationQuery",
        "ConversationCommit",
        "DeliveryQuery",
        "DeliveryCommit",
        "GroupRepository",
        "MessageStoreFactory",
    ] {
        assert!(
            storage_ports.contains(needle),
            "storage ports missing {needle}"
        );
    }
    let files = include_str!("../../asend-kernel/src/files.rs");
    for needle in ["TransferStore", "TransferOperations", "TransferFactory"] {
        assert!(files.contains(needle), "file ports missing {needle}");
    }
    let app = include_str!("../src/app/mod.rs");
    for needle in ["BindingRepository", "OperationPort", "Clock", "AppService"] {
        assert!(app.contains(needle), "application ports missing {needle}");
    }
    let adapter = include_str!("../../asend-store-sqlite/src/lib.rs");
    for needle in ["SqliteMessageStoreFactory", "SqliteTransferFactory"] {
        assert!(adapter.contains(needle), "adapter missing {needle}");
    }
    let adapter_message = include_str!("../../asend-store-sqlite/src/message_store.rs");
    for needle in [
        "impl asend_kernel::ConversationQuery for MessageStore",
        "impl asend_kernel::DeliveryCommit for MessageStore",
        "impl asend_kernel::GroupRepository for MessageStore",
    ] {
        assert!(
            adapter_message.contains(needle),
            "adapter missing impl {needle}"
        );
    }
    let adapter_file = include_str!("../../asend-store-sqlite/src/file_manager.rs");
    for needle in [
        "impl TransferStore for FileManager",
        "impl TransferOperations for FileManager",
    ] {
        assert!(adapter_file.contains(needle), "adapter missing {needle}");
    }
}

#[test]
fn protocol_crate_is_pure_zero_dependency_codec_boundary() {
    let metadata = cargo_metadata();
    let packages = metadata["packages"].as_array().expect("packages");
    let protocol = packages
        .iter()
        .find(|package| package["name"].as_str() == Some("asend-protocol"))
        .expect("missing asend-protocol crate");
    let deps = normal_dependency_names(protocol);
    assert!(
        deps.is_empty(),
        "asend-protocol must have zero normal dependencies: {deps:?}"
    );
    let src = workspace_root().join("crates/asend-protocol/src");
    let mut files = Vec::new();
    walk_rust_sources(&src, &mut files);
    assert!(!files.is_empty(), "missing protocol crate sources");
    let combined: String = files
        .iter()
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    for needle in [
        "encode_message",
        "decode_frame",
        "FrameStream",
        "LogicalChannel",
    ] {
        assert!(combined.contains(needle), "protocol crate missing {needle}");
    }
    for forbidden in [
        "std::net",
        "std::fs",
        "std::sync",
        "std::thread",
        "tokio",
        "rusqlite",
        "rustls",
        "TcpStream",
        "TcpListener",
        "UdpSocket",
    ] {
        assert!(
            !combined.contains(forbidden),
            "protocol crate contains infrastructure token {forbidden:?}"
        );
    }
    let core_lib = include_str!("../src/lib.rs");
    assert!(!core_lib.contains("pub mod protocol"));
    assert!(
        !core_lib.contains("asend_protocol::"),
        "core must not re-export the protocol crate"
    );
}

#[test]
fn kernel_crate_owns_domain_ports_errors_without_infrastructure_adapters() {
    let metadata = cargo_metadata();
    let packages = metadata["packages"].as_array().expect("packages");
    let kernel = packages
        .iter()
        .find(|package| package["name"].as_str() == Some("asend-kernel"))
        .expect("missing asend-kernel crate");
    let deps = normal_dependency_names(kernel);
    for dependency in &deps {
        assert!(
            [
                "asend-protocol",
                "blake3",
                "getrandom",
                "serde",
                "serde_json"
            ]
            .contains(&dependency.as_str()),
            "asend-kernel has unexpected dependency {dependency}: {deps:?}"
        );
    }
    for forbidden in [
        "tokio",
        "tokio-rustls",
        "rustls",
        "rcgen",
        "x509-parser",
        "sha2",
        "time",
        "rusqlite",
        "asend-core",
        "asend-store-sqlite",
    ] {
        assert!(
            !deps.iter().any(|dep| dep == forbidden),
            "asend-kernel must not depend on infrastructure crate {forbidden}: {deps:?}"
        );
    }
    let src = workspace_root().join("crates/asend-kernel/src");
    let mut files = Vec::new();
    walk_rust_sources(&src, &mut files);
    assert!(!files.is_empty(), "missing kernel crate sources");
    let combined: String = files
        .iter()
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    for needle in [
        "pub struct Subject",
        "pub struct EndpointIdentity",
        "pub struct BindingStore",
        "pub struct PairingSession",
        "pub struct LoadControl",
        "pub enum StorageError",
        "pub enum FileError",
        "pub enum PersistError",
        "pub trait ConversationQuery",
        "pub trait DeliveryCommit",
        "pub trait TransferStore",
        "pub trait TransferOperations",
        "pub trait BindingRepository",
        "pub trait OperationPort",
        "pub trait Clock",
        "pub struct OperationRecord",
    ] {
        assert!(combined.contains(needle), "kernel missing {needle}");
    }
    for forbidden in [
        "std::fs",
        "std::net",
        "tokio",
        "rustls",
        "x509_parser",
        "rcgen",
        "rusqlite",
        "TcpStream",
        "TcpListener",
        "UdpSocket",
        "SQLITE",
        "PRAGMA",
        "CREATE TABLE",
    ] {
        assert!(
            !combined.contains(forbidden),
            "kernel contains infrastructure token {forbidden:?}"
        );
    }
    let core_lib = include_str!("../src/lib.rs");
    for removed in [
        "pub mod storage",
        "pub mod load",
        "pub mod credit",
        "pub mod protocol",
    ] {
        assert!(
            !core_lib.contains(removed),
            "core must not keep compatibility module {removed}"
        );
    }
    let core_identity = include_str!("../src/identity.rs");
    assert!(core_identity.contains("rustls"));
    assert!(core_identity.contains("x509_parser"));
    assert!(core_identity.contains("rcgen"));
}

#[test]
fn workspace_features_define_trimmed_profiles_without_security_opt_out() {
    let metadata = cargo_metadata();
    let packages = metadata["packages"].as_array().expect("packages");
    let find = |name: &str| {
        packages
            .iter()
            .find(|package| package["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("missing workspace package {name}"))
    };
    let features = |package: &serde_json::Value| -> serde_json::Map<String, serde_json::Value> {
        package["features"]
            .as_object()
            .unwrap_or_else(|| panic!("missing features for package"))
            .clone()
    };
    let feature_list =
        |features: &serde_json::Map<String, serde_json::Value>, name: &str| -> Vec<String> {
            features
                .get(name)
                .and_then(|value| value.as_array())
                .unwrap_or_else(|| panic!("missing feature {name}"))
                .iter()
                .map(|value| value.as_str().unwrap().to_string())
                .collect()
        };

    let core_pkg = find("asend-core");
    let core = features(core_pkg);
    for name in [
        "default",
        "full",
        "network",
        "messaging",
        "transfer",
        "headless",
    ] {
        assert!(core.contains_key(name), "asend-core missing feature {name}");
    }
    assert!(feature_list(&core, "default").contains(&"full".to_string()));
    assert!(feature_list(&core, "messaging").contains(&"network".to_string()));
    assert!(feature_list(&core, "transfer").contains(&"messaging".to_string()));
    for dep in core_pkg["dependencies"]
        .as_array()
        .expect("core dependencies")
        .iter()
        .filter(|dep| dep["kind"].is_null())
    {
        let name = dep["name"].as_str().unwrap();
        let optional = dep["optional"].as_bool().unwrap_or(false);
        match name {
            "asend-kernel" | "asend-protocol" | "getrandom" | "serde" | "serde_json" => {}
            "tokio" | "tokio-rustls" | "rustls" | "rcgen" | "x509-parser" | "sha2" | "time"
            | "blake3" => assert!(
                optional,
                "asend-core dependency {name} must be optional for trimmed builds"
            ),
            other => assert!(
                optional,
                "asend-core has unclassified strict dependency {other}"
            ),
        }
    }

    let cli = features(find("asend-cli"));
    for name in ["default", "minimal", "messaging", "transfer", "headless"] {
        assert!(cli.contains_key(name), "asend-cli missing feature {name}");
    }
    assert_eq!(feature_list(&cli, "default"), vec!["headless".to_string()]);
    assert!(feature_list(&cli, "headless").contains(&"transfer".to_string()));
    assert!(feature_list(&cli, "transfer").contains(&"messaging".to_string()));

    let adapter = features(find("asend-store-sqlite"));
    assert!(adapter.contains_key("transfer"));
    assert!(feature_list(&adapter, "default").contains(&"transfer".to_string()));

    let mobile = features(find("asend-mobile"));
    assert!(mobile.contains_key("mobile"));
    assert!(feature_list(&mobile, "default").contains(&"mobile".to_string()));

    let desktop = features(find("asend-desktop"));
    assert!(desktop.contains_key("desktop"));
    assert!(feature_list(&desktop, "default").contains(&"desktop".to_string()));

    for package in packages {
        let Some(map) = package["features"].as_object() else {
            continue;
        };
        for feature in map.keys() {
            let lower = feature.to_ascii_lowercase();
            for forbidden in [
                "insecure",
                "skip_tls",
                "no_verify",
                "disable_tls",
                "disable_revocation",
                "disable_persistence",
                "unsafe_security",
            ] {
                assert!(
                    !lower.contains(forbidden),
                    "{} declares forbidden security opt-out feature {feature}",
                    package["name"]
                );
            }
        }
    }

    let core_lib = include_str!("../src/lib.rs");
    for module in [
        "business", "identity", "pairing", "runtime", "node", "transfer", "files",
    ] {
        assert!(
            core_lib.contains(&format!("#[cfg(feature = \"network\")]\npub mod {module};"))
                || core_lib.contains(&format!(
                    "#[cfg(feature = \"transfer\")]\npub mod {module};"
                )),
            "core module {module} must be feature gated"
        );
    }
    for source in [
        include_str!("../src/identity.rs"),
        include_str!("../src/app/bindings.rs"),
        include_str!("../src/persist.rs"),
        include_str!("../src/data_dir.rs"),
        include_str!("../src/binding_repository.rs"),
        include_str!("../src/operations.rs"),
    ] {
        assert!(
            !source.contains("cfg(feature"),
            "security-critical code must not be feature-disabled"
        );
    }
}

#[test]
fn business_paths_use_central_configuration_defaults() {
    let files = include_str!("../src/app/files.rs");
    let messages = include_str!("../src/app/messages.rs");
    let groups = include_str!("../src/app/groups.rs");
    let relay = include_str!("../src/app/relay.rs");
    let bindings = include_str!("../src/app/bindings.rs");
    let desktop_runtime = include_str!("../../asend-desktop/src/runtime.rs");
    let desktop_messages = include_str!("../../asend-desktop/src/messages_api.rs");
    let desktop_pairing = include_str!("../../asend-desktop/src/pairing_api.rs");
    let cli_main = include_str!("../../asend-cli/src/main.rs");
    let cli_file = include_str!("../../asend-cli/src/file_cli.rs");
    for (name, source) in [
        ("app/files", files),
        ("app/messages", messages),
        ("app/groups", groups),
        ("app/relay", relay),
        ("app/bindings", bindings),
        ("desktop/runtime", desktop_runtime),
        ("desktop/messages_api", desktop_messages),
        ("desktop/pairing_api", desktop_pairing),
        ("cli/main", cli_main),
        ("cli/file_cli", cli_file),
    ] {
        for forbidden in [
            "65_536",
            "Duration::from_secs(120)",
            "Duration::from_secs(300)",
            "Duration::from_secs(3600)",
            "Duration::from_millis(250)",
            "Duration::from_secs(5)",
            "Duration::from_millis(100)",
        ] {
            assert!(
                !source.contains(forbidden),
                "{name} still hardcodes scattered business default {forbidden}"
            );
        }
    }
    for (name, source) in [
        ("app/files", files),
        ("app/messages", messages),
        ("app/groups", groups),
        ("app/relay", relay),
        ("desktop/runtime", desktop_runtime),
        ("cli/file_cli", cli_file),
    ] {
        assert!(
            source.contains("from_profile") || source.contains("CAPABILITY_"),
            "{name} must use centralized typed capability profiles"
        );
    }
}

#[test]
fn startup_entries_expose_build_capabilities_and_config_validation() {
    let cli = include_str!("../../asend-cli/src/main.rs");
    let desktop = include_str!("../../asend-desktop/src/entry.rs");
    let mobile = include_str!("../../asend-mobile/src/lib.rs");
    for source in [cli, desktop] {
        assert!(source.contains("capabilities"));
        assert!(source.contains("summary_line") || source.contains("capability_summary"));
    }
    assert!(cli.contains("config-check"));
    assert!(cli.contains("RuntimeOverrides") || cli.contains("ConfigSource"));
    assert!(mobile.contains("BUILD_PROFILE") || mobile.contains("capability_summary"));
    assert!(mobile.contains("summary_line") || mobile.contains("capability_summary"));
}

fn read_workspace_file(path: &str) -> String {
    std::fs::read_to_string(workspace_root().join(path))
        .unwrap_or_else(|error| panic!("missing workspace file {path}: {error}"))
}

fn cargo_tree_packages(package: &str, feature: Option<&str>) -> std::collections::BTreeSet<String> {
    let mut command = std::process::Command::new(env!("CARGO"));
    command
        .current_dir(workspace_root())
        .args(["tree", "-p", package, "--no-default-features"]);
    if let Some(feature) = feature {
        command.args(["--features", feature]);
    }
    command.args(["--edges", "normal", "--offline", "--prefix", "none"]);
    let output = command.output().expect("cargo tree");
    assert!(
        output.status.success(),
        "cargo tree failed for {package}/{feature:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next().map(str::to_string))
        .collect()
}

#[test]
fn independent_profile_dependency_trees_trim_components() {
    let minimal = cargo_tree_packages("asend-cli", Some("minimal"));
    for required in ["asend-protocol", "asend-kernel", "asend-core", "asend-cli"] {
        assert!(
            minimal.contains(required),
            "minimal profile missing {required}: {minimal:?}"
        );
    }
    for forbidden in [
        "tokio",
        "tokio-rustls",
        "rustls",
        "rcgen",
        "x509-parser",
        "sha2",
        "time",
        "rusqlite",
        "asend-store-sqlite",
    ] {
        assert!(
            !minimal.contains(forbidden),
            "minimal profile must not contain {forbidden}: {minimal:?}"
        );
    }

    let mobile = cargo_tree_packages("asend-mobile", Some("mobile"));
    for required in [
        "asend-protocol",
        "asend-kernel",
        "asend-core",
        "asend-store-sqlite",
        "rusqlite",
    ] {
        assert!(
            mobile.contains(required),
            "mobile profile missing {required}: {mobile:?}"
        );
    }
    for forbidden in [
        "tokio",
        "tokio-rustls",
        "rustls",
        "rcgen",
        "x509-parser",
        "sha2",
        "time",
    ] {
        assert!(
            !mobile.contains(forbidden),
            "mobile profile must not contain {forbidden}: {mobile:?}"
        );
    }

    let messaging = cargo_tree_packages("asend-cli", Some("messaging"));
    for required in [
        "asend-store-sqlite",
        "rusqlite",
        "tokio",
        "rustls",
        "tokio-rustls",
        "rcgen",
        "x509-parser",
        "sha2",
        "time",
    ] {
        assert!(
            messaging.contains(required),
            "messaging profile missing {required}: {messaging:?}"
        );
    }

    let desktop = cargo_tree_packages("asend-desktop", Some("desktop"));
    for required in ["asend-desktop", "asend-core", "rusqlite", "rustls", "tokio"] {
        assert!(
            desktop.contains(required),
            "desktop profile missing {required}: {desktop:?}"
        );
    }
}

#[test]
fn ci_rules_baseline_and_architecture_docs_are_checked_in() {
    let ci = read_workspace_file("scripts/ci-check.sh");
    for needle in [
        "cargo fmt --all -- --check",
        "cargo check --workspace --all-targets --locked --offline",
        "cargo clippy --workspace --all-targets --locked --offline -- -D warnings",
        "cargo test --workspace --locked --offline --no-fail-fast",
        "cargo test -p asend-core --test architecture --locked --offline",
        "cargo check -p asend-cli --no-default-features --features minimal --locked --offline",
        "cargo check -p asend-mobile --no-default-features --features mobile --locked --offline",
        "cargo tree",
        "openspec validate --all --strict",
    ] {
        assert!(ci.contains(needle), "ci-check.sh missing {needle:?}");
    }
    let baseline = read_workspace_file("scripts/baseline.sh");
    for needle in [
        "storage_pagination_queue",
        "baseline_pagination",
        "arc06_runtime",
        "arc07_http_lifecycle",
        "asend-bench",
        "m0-accept",
    ] {
        assert!(baseline.contains(needle), "baseline.sh missing {needle:?}");
    }
    let workflow = read_workspace_file(".github/workflows/ci.yml");
    for needle in [
        "scripts/ci-check.sh",
        "scripts/baseline.sh",
        "rustc --version",
        "cargo --version",
    ] {
        assert!(workflow.contains(needle), "CI workflow missing {needle:?}");
    }
    let architecture = read_workspace_file("docs/architecture.md");
    for needle in [
        "asend-protocol",
        "asend-kernel",
        "asend-core",
        "asend-store-sqlite",
        "asend-cli",
        "asend-desktop",
        "asend-mobile",
        "asend-bench",
        "minimal",
        "messaging",
        "transfer",
        "headless",
        "desktop",
        "mobile",
        "schema",
        "回退",
    ] {
        assert!(
            architecture.contains(needle),
            "architecture doc missing {needle:?}"
        );
    }
    let adr = read_workspace_file("docs/adr/ADR-005-architecture-governance.md");
    for needle in [
        "asend-protocol",
        "asend-kernel",
        "asend-store-sqlite",
        "可逆退出",
        "版本",
    ] {
        assert!(adr.contains(needle), "ADR-005 missing {needle:?}");
    }
}

#[test]
fn dead_code_and_legacy_wrappers_are_removed_from_sources() {
    let crates_dir = workspace_root().join("crates");
    let mut sources = Vec::new();
    for entry in std::fs::read_dir(&crates_dir).unwrap() {
        let crate_dir = entry.unwrap().path();
        let src = crate_dir.join("src");
        if src.is_dir() {
            walk_rust_sources(&src, &mut sources);
        }
    }
    assert!(!sources.is_empty());
    for path in sources {
        let source = std::fs::read_to_string(&path).unwrap();
        for forbidden in [
            "_unused(",
            "#[allow(dead_code)]",
            "dispatch_fixed_group_scheduled",
            "send_file_transfer_scheduled",
            "receive_file_transfer_scheduled",
            "ConnectionIo::direct",
            "with_timeouts",
            "ensure_conversation_columns",
            "PRAGMA table_info",
            "ALTER TABLE",
            "M0.1 scaffold",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} still contains dead/legacy marker {forbidden:?}",
                path.display()
            );
        }
    }
}

#[test]
fn tests_use_portable_temp_paths() {
    let crates_dir = workspace_root().join("crates");
    let mut sources = Vec::new();
    for entry in std::fs::read_dir(&crates_dir).unwrap() {
        let tests = entry.unwrap().path().join("tests");
        if tests.is_dir() {
            walk_rust_sources(&tests, &mut sources);
        }
    }
    assert!(!sources.is_empty());
    let hardcoded = format!("{}{}", '/', "tmp/");
    for path in sources {
        let source = std::fs::read_to_string(&path).unwrap();
        assert!(
            !source.contains(&hardcoded),
            "{} hardcodes a POSIX temp path; use std::env::temp_dir()",
            path.display()
        );
    }
}
