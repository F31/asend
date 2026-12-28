use std::path::PathBuf;

fn ui_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ui")
}

fn ui_manifest_parts(kind: &str) -> Vec<String> {
    std::fs::read_to_string(ui_root().join("manifest.txt"))
        .expect("read ui manifest")
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let mut parts = line.split_whitespace();
            let entry_kind = parts.next().expect("manifest kind");
            let path = parts.next().expect("manifest path");
            (entry_kind == kind).then(|| path.to_string())
        })
        .collect()
}

fn ui_asset_text(parts: &[String]) -> String {
    parts
        .iter()
        .map(|part| {
            std::fs::read_to_string(ui_root().join(part))
                .unwrap_or_else(|e| panic!("read ui asset part {part}: {e}"))
        })
        .collect::<Vec<_>>()
        .join("")
}

fn ui_app_js() -> String {
    ui_asset_text(&ui_manifest_parts("app"))
}

fn ui_style_css() -> String {
    ui_asset_text(&ui_manifest_parts("style"))
}

fn ui_index_html() -> String {
    let index = ui_manifest_parts("index");
    assert_eq!(index.len(), 1);
    std::fs::read_to_string(ui_root().join(&index[0])).expect("read ui index")
}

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
fn hosting_domain_stays_pure_and_adapter_owns_bounded_storage() {
    let domain = include_str!("../../asend-kernel/src/hosting.rs");
    for forbidden in [
        "rusqlite",
        "Connection",
        "PRAGMA",
        "CREATE TABLE",
        "SELECT ",
        "INSERT ",
        "UPDATE ",
        "DELETE ",
        "std::fs",
        "std::net",
        "TcpStream",
    ] {
        assert!(
            !domain.contains(forbidden),
            "kernel hosting domain contains infrastructure detail {forbidden:?}"
        );
    }
    for needle in [
        "HostingRepository",
        "HostingFactory",
        "HostingError",
        "HostingContentStore",
        "HostingResourceLedger",
        "HostingResourceScope",
        "hosting_resource_ledger_id",
        "HostingStorageCapabilities",
        "HostingStorageDecisionDenial",
        "HostingStorageRequirement",
        "evaluate_hosting_storage_candidate",
        "select_hosting_storage_candidate",
        "HostingContribution",
        "HostingContributionState",
    ] {
        assert!(domain.contains(needle), "hosting domain missing {needle}");
    }
    let adapter = include_str!("../../asend-store-sqlite/src/hosting_manager.rs");
    for needle in [
        "SqliteWriter",
        "SqliteReader",
        "SQLITE_OPEN_READ_ONLY",
        "TransactionBehavior::Immediate",
        "HOSTING_SCHEMA_SQL",
        "CREATE TABLE hosting_nodes",
        "CREATE TABLE hosting_resource_ledger",
        "load_resource_ledger_conn",
        "CREATE TABLE hosting_contributions",
        "load_contribution_conn",
    ] {
        assert!(adapter.contains(needle), "hosting adapter missing {needle}");
    }
    assert!(!adapter.contains("Mutex<Connection>"));
    assert!(!adapter.contains("ALTER TABLE"));
    assert!(!adapter.contains("PRAGMA table_info"));
    let config = include_str!("../../asend-kernel/src/config.rs");
    assert!(config.contains("HOSTING_SCHEMA_VERSION"));
    assert!(config.contains("HOSTING_DB_FILE"));
    assert!(config.contains("HOSTING_BANDWIDTH_WINDOW_MS"));
    let lib = include_str!("../../asend-store-sqlite/src/lib.rs");
    assert!(lib.contains("SqliteHostingFactory"));
    assert!(lib.contains("HostingManager"));
}

#[test]
fn hosting_application_service_and_desktop_adapter_keep_authorization_centralized() {
    let app = include_str!("../src/app/hosting.rs");
    for needle in [
        "HostingRepository",
        "create_hosting_device_grant",
        "create_hosting_group_grant",
        "issue_hosting_permit",
        "authorize_hosting_action",
        "create_hosting_assignment",
        "acquire_hosting_lease",
        "activate_hosting_lease",
        "unfreeze_hosting_lease",
        "HostingLeaseUnfreezeRequest",
        "ROLLED_BACK_TARGET_NOT_ACTIVATED",
        "ROLLED_BACK",
        "UNFROZEN",
        "authorize_hosting_write",
        "recover_hosting_state",
        "admit_hosting_capacity",
        "hosting_health",
        "revoke_hosting_grant",
        "revoke_hosting_assignment",
        "expire_hosting_records",
        "cleanup_hosting_assignment",
        "hosting_events",
        "prepare_hosting_object",
        "copy_hosting_object_replica",
        "publish_hosting_object",
        "retrieve_hosting_object",
        "import_hosting_file",
        "sync_assignment_storage_ledger",
        "charge_hosting_bandwidth",
        "HostingResourceLedger",
        "HostingResourceScope",
        "HOSTING_BANDWIDTH_LIMIT_EXCEEDED",
        "HOSTING_BANDWIDTH_WINDOW_INVALID",
        "hosting_storage_adapter_decision",
        "ensure_hosting_storage_adapter_eligible",
        "HostingStorageRequirement::StrictRevocation",
        "evaluate_hosting_external_storage_candidate",
        "save_hosting_object_local",
        "HostingLocalSaveRequest",
        "HostingLocalSaveOutcome",
        "FILE_COMMIT_BARRIER_COMPLETED",
        "HOSTING_LOCAL_SAVE_CONFLICT",
        "enable_hosting_contribution",
        "record_hosting_contribution_upload",
        "stop_hosting_contribution",
        "HOSTING_CONTRIBUTION_CONSENT_REQUIRED",
        "HOSTING_CONTRIBUTION_NOT_OWNER",
        "HOSTING_CONTRIBUTION_STOPPED",
        "ContributionUpdated",
        "hosting_platform_health",
        "hosting_platform_events",
        "hosting_platform_ops_snapshot",
        "record_platform_operator_access",
        "HostingPlatformAccessAction",
        "PlatformAccess",
        "PLATFORM_STATUS_READ",
        "PLATFORM_EVENTS_READ",
        "authorize_platform_operator",
        "reject_platform_service_subject",
        "request_platform_control",
        "HostingPlatformControlAction",
        "HOSTING_PLATFORM_CONTROL_NOT_FROZEN",
        "PLATFORM_LEASE_RECOVERY_REFUSED",
        "PLATFORM_FORCE_TAKEOVER_REFUSED",
        "PLATFORM_REMOTE_WRITE_REFUSED",
        "HostingFileImportRequest",
        "HostingGrantSummary",
        "HOSTING_PLATFORM_DISABLED",
        "HOSTING_PLATFORM_SERVICE_SUBJECT_MISMATCH",
        "HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN",
        "HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED",
        "HostingTenantScope::SelfHosted",
        "HOSTING_TAKEOVER_BLOCKED",
        "HOSTING_SCOPE_EMPTY",
        "HOSTING_GRANT_REVOKED",
        "HOSTING_TENANT_MISMATCH",
        "HOSTING_CAPACITY_INSUFFICIENT",
        "HOSTING_STORAGE_READ_ONLY",
        "HOSTING_STORAGE_ENOSPC",
        "HOSTING_REPLICA_UNVERIFIED",
        "HOSTING_SOURCE_UNREACHABLE",
        "HOSTING_ASSIGNMENT_REVOKED",
        "HOSTING_ASSIGNMENT_EXPIRED",
        "HOSTING_GENERATION_STALE",
        "HOSTING_CLEANUP_BLOCKED",
        "CLEANUP_PARTIAL",
        "USER_LOCAL_COPIES_NOT_VERIFIED",
        "HOSTING_DIGEST_MISMATCH",
        "HOSTING_CONTENT_DIGEST_MISMATCH",
        "FILE_COMMIT_BARRIER_REQUIRED",
    ] {
        assert!(app.contains(needle), "hosting app missing {needle}");
    }
    let app_mod = include_str!("../src/app/mod.rs");
    assert!(app_mod.contains("hosting: Arc<dyn HostingRepository>"));
    assert!(app_mod.contains("hosting_content: Arc<dyn HostingContentStore>"));
    assert!(app_mod.contains("hosting_platform: HostingPlatformConfig"));
    assert!(app_mod.contains("with_hosting_platform_config"));
    let kernel_config = include_str!("../../asend-kernel/src/config.rs");
    for needle in [
        "HostingPlatformConfig",
        "HostingPlatformOverrides",
        "HostingPlatformKey",
        "--platform-enable",
        "--platform-tenant",
        "platform settings require explicit platform_enable=true",
    ] {
        assert!(
            kernel_config.contains(needle),
            "kernel config missing platform guard {needle}"
        );
    }
    let state = include_str!("../../asend-desktop/src/state.rs");
    assert!(state.contains("open_app_with_platform"));
    assert!(state.contains("with_hosting_platform_config"));
    let entry = include_str!("../../asend-desktop/src/entry.rs");
    for needle in ["HostingPlatformOverrides", "--platform-enable"] {
        assert!(entry.contains(needle), "desktop entry missing {needle}");
    }
    assert!(!entry.contains("std::env::var"));
    let content_store = include_str!("../src/hosting_content.rs");
    assert!(content_store.contains("FileHostingContentStore"));
    assert!(content_store.contains("crate::persist::atomic_write"));
    assert!(content_store.contains("fn capabilities(&self) -> HostingStorageCapabilities"));
    assert!(content_store.contains("external_object_storage: false"));
    assert!(content_store.contains("HostingStorageRevocationPropagation::Immediate"));
    assert!(!content_store.contains("rusqlite"));
    let adapter = include_str!("../../asend-desktop/src/hosting_api.rs");
    let adapter_compact: String = adapter.split_whitespace().collect();
    for needle in [
        "recheck_write_permission",
        "state.app.register_hosting_node",
        "state.app.create_hosting_device_grant",
        "state.app.create_hosting_group_grant",
        "state.app.issue_hosting_permit",
        "state.app.authorize_hosting_action",
        "state.app.hosting_workspace",
        "state.app.create_hosting_assignment",
        "state.app.acquire_hosting_lease",
        "state.app.import_hosting_file",
        "state.app.revoke_hosting_grant",
        "state.app.revoke_hosting_assignment",
        "state.app.cleanup_hosting_assignment",
        "state.app.save_hosting_object_local",
        "state.app.enable_hosting_contribution",
        "state.app.record_hosting_contribution_upload",
        "state.app.stop_hosting_contribution",
    ] {
        assert!(
            adapter.contains(needle) || adapter_compact.contains(needle),
            "desktop hosting adapter missing {needle}"
        );
    }
    for forbidden in ["rusqlite", "HostingManager", "CREATE TABLE", "SELECT "] {
        assert!(
            !adapter.contains(forbidden),
            "desktop hosting adapter bypasses app service: {forbidden}"
        );
    }
    let config = include_str!("../../asend-desktop/src/config.rs");
    for route in [
        "ROUTE_HOSTING_NODES",
        "ROUTE_HOSTING_DEVICE_GRANTS",
        "ROUTE_HOSTING_GROUP_GRANTS",
        "ROUTE_HOSTING_PERMITS",
        "ROUTE_HOSTING_AUTHORIZE",
        "ROUTE_HOSTING_ASSIGNMENTS",
        "ROUTE_HOSTING_ASSIGNMENTS_REVOKE",
        "ROUTE_HOSTING_LEASES",
        "ROUTE_HOSTING_OBJECTS_IMPORT",
        "ROUTE_HOSTING_OBJECTS_SAVE",
        "ROUTE_HOSTING_CONTRIBUTIONS",
        "ROUTE_HOSTING_CONTRIBUTIONS_UPLOAD",
        "ROUTE_HOSTING_CONTRIBUTIONS_STOP",
        "ROUTE_HOSTING_GRANTS_REVOKE",
        "ROUTE_HOSTING_CLEANUP",
    ] {
        assert!(config.contains(route), "missing hosting route {route}");
    }
    let requests = include_str!("../../asend-desktop/src/requests.rs");
    for parser in [
        "parse_hosting_node_body",
        "parse_hosting_device_grant_body",
        "parse_hosting_group_grant_body",
        "parse_hosting_permit_body",
        "parse_hosting_authorize_body",
        "parse_hosting_assignment_body",
        "parse_hosting_lease_body",
        "parse_hosting_object_import_body",
        "parse_hosting_object_save_body",
        "parse_hosting_contribution_enable_body",
        "parse_hosting_contribution_upload_body",
        "parse_hosting_contribution_stop_body",
        "parse_hosting_grant_revoke_body",
        "parse_hosting_assignment_revoke_body",
        "parse_hosting_cleanup_body",
    ] {
        assert!(requests.contains(parser), "missing hosting parser {parser}");
    }
    let hosting_cli = include_str!("../../asend-cli/src/hosting_cli.rs");
    for needle in [
        "import_hosting_file",
        "revoke_hosting_grant",
        "revoke_hosting_assignment",
        "cleanup_hosting_assignment",
        "save_hosting_object_local",
        "enable_hosting_contribution",
        "record_hosting_contribution_upload",
        "stop_hosting_contribution",
        "--allow-contribute",
        "hosting-download",
        "hosting-contribute-enable",
        "hosting-contribute-upload",
        "hosting-contribute-stop",
        "hosting_workspace",
        "asend-hosting object object_id=",
        "asend-hosting contribution contribution_id=",
        "hosting_events",
        "HostingPlatformOverrides",
        "open_app_with_platform",
        "hosting-platform-status",
        "hosting-platform-events",
        "hosting-platform-export",
        "record_platform_operator_access",
        "hosting_platform_ops_snapshot",
        "--platform-enable",
        "--platform-tenant",
        "provider=",
    ] {
        assert!(hosting_cli.contains(needle), "hosting cli missing {needle}");
    }
    for forbidden in [
        "rusqlite",
        "MessageStore::open",
        "AppService::from_data_dir",
    ] {
        assert!(
            !hosting_cli.contains(forbidden),
            "hosting cli adapter bypasses app service: {forbidden}"
        );
    }
    for forbidden in ["TcpStream", "TcpListener", "std::net"] {
        assert!(
            !hosting_cli.contains(forbidden),
            "hosting cli ops must remain local/read-only without network: {forbidden}"
        );
    }
    let cli_main = include_str!("../../asend-cli/src/main.rs");
    assert!(cli_main.contains("hosting_cli::run"));
    for command in [
        "hosting-download",
        "hosting-contribute-enable",
        "hosting-contribute-upload",
        "hosting-contribute-stop",
        "hosting-platform-status",
        "hosting-platform-events",
        "hosting-platform-export",
    ] {
        assert!(cli_main.contains(command), "cli dispatch missing {command}");
    }
    let app_js = ui_app_js();
    for needle in [
        "openHostingWizard",
        "/api/v1/hosting/assignments",
        "/api/v1/hosting/leases",
        "/api/v1/hosting/objects/import",
        "/api/v1/hosting/grants/revoke",
        "/api/v1/hosting/assignments/revoke",
        "/api/v1/hosting/cleanup",
    ] {
        assert!(app_js.contains(needle), "hosting UI missing {needle}");
    }
}

#[test]
fn hosting_platform_ops_and_remote_control_contract_stay_local_and_unfrozen() {
    let contract =
        include_str!("../../../docs/contracts/hosting-platform-remote-control-contract.md");
    for needle in [
        "DRAFT_NOT_FROZEN",
        "NOT_RUN",
        "双向 TLS",
        "service_subject",
        "tenant_id",
        "operation_id",
        "replay",
        "revision",
        "writer_generation",
        "old_writer_isolated",
        "SAVED",
        "X101",
        "r2",
        "loopback",
        "content bytes",
        "独立审批",
        "默认关闭",
    ] {
        assert!(
            contract.contains(needle),
            "remote control contract missing {needle}"
        );
    }
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("hosting_platform")
            && !protocol.contains("HOSTING_PLATFORM")
            && !protocol.contains("PlatformControl"),
        "remote platform control must not be injected into r2 protocol frames"
    );
    let cli = include_str!("../../asend-cli/src/hosting_cli.rs");
    for needle in [
        "HostingPlatformAccessAction::StatusRead",
        "HostingPlatformAccessAction::EventsRead",
        "hosting_platform_ops_snapshot",
        "record_platform_operator_access",
        "write_performed=false",
        "content_access=false",
        "bypasses_user_grants=false",
        "force_takeover=false",
        "platform-object object_id=",
        "platform-contribution contribution_id=",
        "objects={} contributions={}",
    ] {
        assert!(cli.contains(needle), "platform ops cli missing {needle}");
    }
}

#[test]
fn hosting_storage_adapter_decision_rejects_non_strict_external_storage() {
    let adr = include_str!("../../../docs/adr/ADR-008-hosting-storage-adapter-decision.md");
    for needle in [
        "ND39",
        "不选入严格候选",
        "PerRequestAuthorization",
        "OpaqueCapabilityUrl",
        "Immediate",
        "Bounded",
        "None",
        "max_cache_ttl_ms",
        "external_object_storage",
        "HostOnly",
        "ProviderVisible",
        "region",
        "不自动降级",
        "SAVED",
        "FileHostingContentStore",
        "NOT_RUN",
    ] {
        assert!(
            adr.contains(needle),
            "storage adapter ADR missing decision guard {needle}"
        );
    }
    let app = include_str!("../src/app/hosting.rs");
    let guard_count = app
        .matches("ensure_hosting_storage_adapter_eligible()?")
        .count();
    assert!(
        guard_count >= 5,
        "hosting content write/read paths must recheck storage adapter eligibility"
    );
    assert!(app.contains("HOSTING_STORAGE_REVOCATION_UNPROVEN") || app.contains("as_reason_code"));
}

#[test]
fn hosting_files101_local_save_and_contribution_are_default_off_and_reversible() {
    let adr = include_str!("../../../docs/adr/ADR-009-hosting-files101-local-model.md");
    for needle in [
        "ND45",
        "ND46",
        "ND47",
        "save_local_object",
        "commit_prepare",
        "publish_rename",
        "commit_finish",
        "incoming",
        "device_owner_consent",
        "contribute",
        "STOPPED",
        "NOT_RUN",
        "不修改原生 r2 协议",
    ] {
        assert!(
            adr.contains(needle),
            "files101 ADR missing decision guard {needle}"
        );
    }
    let app = include_str!("../src/app/hosting.rs");
    for needle in [
        "save_hosting_object_local",
        "enable_hosting_contribution",
        "record_hosting_contribution_upload",
        "stop_hosting_contribution",
        "hosting_workspace",
        "HostingWorkspaceProjection",
        "HostingObjectSummary",
        "HostingContributionSummary",
        "HOSTING_LOCAL_SAVE_CONFLICT",
        "HOSTING_CONTRIBUTION_CONSENT_REQUIRED",
        "HOSTING_CONTRIBUTION_NOT_OWNER",
        "HOSTING_CONTRIBUTION_STOPPED",
        "FILE_COMMIT_BARRIER_COMPLETED",
    ] {
        assert!(
            app.contains(needle),
            "hosting files101 app missing {needle}"
        );
    }
    let hosting_api = include_str!("../../asend-desktop/src/hosting_api.rs");
    assert!(hosting_api.contains("state.app.hosting_workspace"));
    for needle in [
        "hosting_object_summary_json",
        "hosting_contribution_summary_json",
        "\"objects\"",
        "\"contributions\"",
    ] {
        assert!(
            hosting_api.contains(needle),
            "desktop hosting workspace projection missing {needle}"
        );
    }
    let summary_start = hosting_api
        .find("fn hosting_object_summary_json")
        .expect("hosting object summary serializer missing");
    let summary_end = hosting_api
        .find("pub(crate) fn hosting_health_json")
        .expect("hosting health serializer missing");
    assert!(summary_start < summary_end);
    let summary_src = &hosting_api[summary_start..summary_end];
    for forbidden in ["rusqlite", "storage_ref", "source_path", "operation_id"] {
        assert!(
            !summary_src.contains(forbidden),
            "desktop hosting workspace projection summary must stay public: {forbidden}"
        );
    }
    let app_js = ui_app_js();
    for needle in [
        "hosting-files101",
        "hosting-member-domain",
        "hosting-save-filename",
        "hosting-contribute-consent",
        "hosting-contribute-bandwidth",
        "hosting-contribute-expiry-ms",
        "hostingDefaultContributionExpiry",
        "/api/v1/hosting/objects/save",
        "/api/v1/hosting/contributions",
        "/api/v1/hosting/contributions/stop",
        "hosting-save-",
        "hosting-contribute-enable-",
        "hosting-stop-",
        "真实文件提交屏障",
        "不会删除本机原件或已保存副本",
        "assignmentStates",
        "仅 ACTIVE 分配下的已发布对象显示保存/协传入口",
        "保存/协传入口已关闭",
    ] {
        assert!(
            app_js.contains(needle),
            "desktop files101 UI missing {needle}"
        );
    }
    let file_manager = include_str!("../../asend-store-sqlite/src/file_manager.rs");
    for needle in [
        "fn save_local_object",
        "fn commit_prepare_at",
        "fn publish_rename_at",
        "fn commit_finish_at",
    ] {
        assert!(
            file_manager.contains(needle),
            "file manager missing local save barrier {needle}"
        );
    }
}

#[test]
fn hosting_cleanup_erases_only_controlled_bytes_and_reports_failures_honestly() {
    let adr = include_str!("../../../docs/adr/ADR-010-hosting-cleanup-controlled-erasure.md");
    for needle in [
        "HOST-17",
        "erase_object",
        "controlled_replicas_erased",
        "CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED",
        "USER_LOCAL_COPIES_NOT_VERIFIED",
        "complete=false",
        "user_local_copies_removed=false",
        "FileHostingContentStore",
        "外部存储",
        "NOT_RUN",
    ] {
        assert!(
            adr.contains(needle),
            "cleanup erasure ADR missing decision guard {needle}"
        );
    }
    let kernel = include_str!("../../asend-kernel/src/hosting.rs");
    assert!(kernel.contains("fn erase_object"));
    let content = include_str!("../src/hosting_content.rs");
    for needle in [
        "fn erase_object",
        "validate_storage_ref",
        "std::fs::remove_file",
        "ErrorKind::NotFound",
    ] {
        assert!(
            content.contains(needle),
            "local content store missing erase guard {needle}"
        );
    }
    let app = include_str!("../src/app/hosting.rs");
    for needle in [
        "controlled_replicas_erased",
        "erase_object(&self.data_dir, &replica.storage_ref)",
        "ensure_hosting_storage_adapter_eligible().is_ok()",
        "CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED",
    ] {
        assert!(app.contains(needle), "cleanup app missing {needle}");
    }
    let adapter = include_str!("../../asend-desktop/src/hosting_api.rs");
    assert!(adapter.contains("\"controlled_replicas_erased\""));
    let cli = include_str!("../../asend-cli/src/hosting_cli.rs");
    assert!(cli.contains("controlled_replicas_erased="));
    let app_js = ui_app_js();
    assert!(app_js.contains("cleanup.controlled_replicas_erased"));
}

#[test]
fn hosting_contribution_lifecycle_expiry_is_honest_and_retains_bytes() {
    let adr = include_str!("../../../docs/adr/ADR-009-hosting-files101-local-model.md");
    for needle in [
        "HOST-18",
        "expired_contributions",
        "CONTRIBUTION_EXPIRED",
        "HOSTING_CONTRIBUTION_EXPIRED",
        "Active 协传",
        "不删除成员个人原件或已保存副本",
    ] {
        assert!(
            adr.contains(needle),
            "files101 ADR missing lifecycle guard {needle}"
        );
    }
    let app = include_str!("../src/app/hosting.rs");
    for needle in [
        "expired_contributions",
        "CONTRIBUTION_EXPIRED",
        "expire_contribution_record",
        "expire_contributions_for_assignment",
        "HostingContributionState::Active",
        "HostingContributionState::Expired",
    ] {
        assert!(app.contains(needle), "hosting app missing {needle}");
    }
    let app_js = ui_app_js();
    for needle in [
        "contribution.state === \"EXPIRED\"",
        "协传已过期或随托管撤销/清理失效",
        "不再接受新上传",
        "不会删除本机原件或已保存副本",
    ] {
        assert!(app_js.contains(needle), "files101 UI missing {needle}");
    }
    let desktop_lifecycle =
        include_str!("../../asend-desktop/tests/hosting_contribution_lifecycle.rs");
    assert!(desktop_lifecycle.contains("HOSTING_CONTRIBUTION_EXPIRED"));
    assert!(desktop_lifecycle.contains("\"EXPIRED\""));
    let core_lifecycle = include_str!("hosting_contribution_lifecycle.rs");
    assert!(core_lifecycle.contains("CONTRIBUTION_EXPIRED"));
    assert!(core_lifecycle.contains("expired_contributions"));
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
        "hosting_api",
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

#[test]
fn hosting_cross_machine_contract_proposal_stays_unfrozen_and_separate_from_r2() {
    let adr = include_str!("../../../docs/adr/ADR-011-hosting-cross-machine-contract-proposal.md");
    for needle in [
        "PROPOSED_NOT_FROZEN",
        "DRAFT_NOT_FROZEN",
        "NOT_RUN",
        "asend-hosting/1",
        "r2",
        "X101",
        "mTLS",
        "service_subject",
        "tenant_id",
        "operation_id",
        "replay",
        "old_writer_isolated",
        "SAVED",
        "FILE_COMMIT_BARRIER_COMPLETED",
        "loopback",
        "默认关闭",
        "独立审批",
        "可逆退出",
    ] {
        assert!(
            adr.contains(needle),
            "cross-machine hosting contract proposal missing guard {needle}"
        );
    }
    let kernel_config = include_str!("../../asend-kernel/src/config.rs");
    assert!(
        kernel_config.contains("HOSTING_REMOTE_CONTROL_STATE: &str = \"NOT_FROZEN\""),
        "remote control state must stay NOT_FROZEN until review approves the contract"
    );
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("asend-hosting/1") && !protocol.contains("HostingCrossMachine"),
        "proposal must not inject a hosting transport into the frozen r2 protocol crate"
    );
}

#[test]
fn hosting_cross_machine_contract_review_records_blockers_and_phased_cards() {
    let review =
        include_str!("../../../openspec/changes/m1-hosting-grant/cross-machine-contract-review.md");
    for needle in [
        "HOST-38",
        "APPROVED_FOR_PHASE0_IMPLEMENTATION",
        "PROPOSED_NOT_FROZEN",
        "DRAFT_NOT_FROZEN",
        "NOT_RUN",
        "HOST-39",
        "HOST-40",
        "HOST-41",
        "HOST-42",
        "HOST-43",
        "HOST-44",
        "HOST-45",
        "HOST-46",
        "replay",
        "schema",
        "SAVED",
        "FILE_COMMIT_BARRIER_COMPLETED",
        "old_writer_isolated",
        "独立审批",
    ] {
        assert!(
            review.contains(needle),
            "cross-machine contract review missing guard {needle}"
        );
    }
    let adr = include_str!("../../../docs/adr/ADR-011-hosting-cross-machine-contract-proposal.md");
    assert!(
        adr.contains("HOST-38 评审修订结论"),
        "ADR-011 must record the HOST-38 review revisions"
    );
    assert!(
        adr.contains("Phase 0"),
        "ADR-011 must define the Phase 0 logical contract boundary"
    );
}

#[test]
fn hosting_remote_logical_contract_stays_pure_and_transport_free() {
    let remote = include_str!("../../asend-kernel/src/hosting_remote.rs");
    for forbidden in [
        "std::net",
        "TcpStream",
        "TcpListener",
        "UdpSocket",
        "tokio",
        "rustls",
        "rusqlite",
        "std::fs",
        "serde",
        "asend-hosting/1",
    ] {
        assert!(
            !remote.contains(forbidden),
            "phase 0 remote logical contract must stay pure; found {forbidden:?}"
        );
    }
    for needle in [
        "validate_hosting_remote_request",
        "validate_hosting_remote_response",
        "HostingRemoteRequest",
        "HostingRemoteResponse",
        "HostingRemoteValidationError",
        "old_writer_isolated",
        "ControlNotFrozen",
        "HOSTING_REMOTE_RESULT_UNKNOWN",
        "authoritative_query_required",
    ] {
        assert!(
            remote.contains(needle),
            "phase 0 remote logical contract missing {needle}"
        );
    }
    let kernel_lib = include_str!("../../asend-kernel/src/lib.rs");
    assert!(kernel_lib.contains("pub use hosting_remote::*;"));
}

#[test]
fn hosting_wire_codec_stays_pure_and_unwired() {
    let wire = include_str!("../../asend-kernel/src/hosting_wire.rs");
    for forbidden in [
        "std::net",
        "TcpStream",
        "TcpListener",
        "UdpSocket",
        "tokio",
        "rustls",
        "rusqlite",
        "std::fs",
        "serde",
        "asend_protocol",
        "asend-hosting/1",
    ] {
        assert!(
            !wire.contains(forbidden),
            "hosting wire codec must stay pure and unwired; found {forbidden:?}"
        );
    }
    for needle in [
        "encode_hosting_remote_request",
        "decode_hosting_remote_request",
        "encode_hosting_remote_response",
        "decode_hosting_remote_response",
        "MAX_HOSTING_WIRE_FRAME",
        "UnsupportedVersion",
        "UnknownField",
        "OutOfOrderField",
        "WrongWireType",
    ] {
        assert!(wire.contains(needle), "hosting wire codec missing {needle}");
    }
    let contract =
        include_str!("../../../openspec/changes/m1-hosting-grant/cross-machine-wire-contract.md");
    for needle in [
        "PROPOSED_NOT_FROZEN",
        "APPROVED_FOR_PURE_CODEC_ONLY",
        "NOT_RUN",
        "16384",
        "canonical",
        "r2",
        "X101",
        "asend-hosting/1",
        "hosting_wire",
    ] {
        assert!(
            contract.contains(needle),
            "cross-machine wire contract missing guard {needle}"
        );
    }
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("hosting_wire") && !protocol.contains("HostingWire"),
        "r2 protocol crate must not include the hosting wire module"
    );
    let protocol_src = workspace_root().join("crates/asend-protocol/src");
    let mut files = Vec::new();
    walk_rust_sources(&protocol_src, &mut files);
    for path in files {
        let source = std::fs::read_to_string(&path).unwrap();
        assert!(
            !source.contains("hosting_wire") && !source.contains("HostingWire"),
            "r2 protocol sources must not include hosting wire codec: {}",
            path.display()
        );
    }
}

#[test]
fn hosting_remote_replay_and_schema_v2_migration_stay_explicit_and_scoped() {
    let config = include_str!("../../asend-kernel/src/config.rs");
    assert!(config.contains("HOSTING_SCHEMA_VERSION: u32 = 2"));
    let remote = include_str!("../../asend-kernel/src/hosting_remote.rs");
    for needle in [
        "HostingRemoteRequestRecord",
        "verify_replay",
        "ClockUntrusted",
        "OperationConflict",
    ] {
        assert!(
            remote.contains(needle),
            "kernel replay contract missing {needle}"
        );
    }
    let domain = include_str!("../../asend-kernel/src/hosting.rs");
    for needle in [
        "save_remote_request",
        "load_remote_request",
        "ClockUntrusted",
    ] {
        assert!(
            domain.contains(needle),
            "kernel hosting port missing {needle}"
        );
    }
    let schema = include_str!("../../asend-store-sqlite/src/schema.rs");
    for needle in [
        "SchemaMigration",
        "initialize_or_migrate",
        "required_source_tables",
        "pragma_update(None, \"user_version\"",
    ] {
        assert!(
            schema.contains(needle),
            "schema migration helper missing {needle}"
        );
    }
    assert!(!schema.contains("ALTER TABLE"));
    let adapter = include_str!("../../asend-store-sqlite/src/hosting_manager.rs");
    for needle in [
        "CREATE TABLE hosting_remote_requests",
        "CREATE TABLE IF NOT EXISTS hosting_remote_requests",
        "HOSTING_MIGRATION_V1_TO_V2_SQL",
        "initialize_or_migrate",
        "save_remote_request",
        "load_remote_request",
        "verify_replay",
        "idx_hosting_remote_requests_nonce",
    ] {
        assert!(adapter.contains(needle), "hosting adapter missing {needle}");
    }
    assert!(!adapter.contains("ALTER TABLE"));
    assert!(!adapter.contains("PRAGMA table_info"));
    let app = include_str!("../src/app/hosting.rs");
    assert!(app.contains("HostingError::ClockUntrusted"));
    assert!(app.contains("\"CLOCK_UNTRUSTED\""));
}

#[test]
fn hosting_remote_ops_channel_is_explicit_mtls_and_read_only() {
    let identity = include_str!("../../asend-kernel/src/identity.rs");
    assert!(identity.contains("HOSTING_OPS_ALPN: &[u8] = b\"asend-hosting/1\""));
    let config = include_str!("../../asend-kernel/src/config.rs");
    assert!(config.contains("DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT"));
    let remote_ops = include_str!("../src/hosting_remote_ops.rs");
    for forbidden in [
        "asend_protocol",
        "Envelope",
        "FrameStream",
        "X-Asend-Token",
        "loopback_token",
        "runtime_token",
    ] {
        assert!(
            !remote_ops.contains(forbidden),
            "remote ops channel must not reuse r2/loopback token: found {forbidden:?}"
        );
    }
    for needle in [
        "HostingRemoteOpsServerConfig",
        "HostingRemoteOpsClientConfig",
        "pairing_server_config",
        "pairing_client_config",
        "HOSTING_OPS_ALPN",
        "validate_hosting_remote_request",
        "validate_hosting_remote_response",
        "save_hosting_platform_access_and_request",
        "hosting_platform_ops_snapshot",
        "hosting_platform_events",
        "HostingRemoteResponse::unknown",
        "HOSTING_REMOTE_ACTION_UNSUPPORTED",
        "content_bytes_accessible",
        "authoritative_query_required",
    ] {
        assert!(
            remote_ops.contains(needle),
            "remote ops module missing {needle}"
        );
    }
    assert!(remote_ops.contains("PlatformStatusRead"));
    assert!(remote_ops.contains("PlatformEventsRead"));
    assert!(!remote_ops.contains("PlatformRemoteWrite =>"));
    let cli_main = include_str!("../../asend-cli/src/main.rs");
    for command in [
        "hosting-platform-remote-serve",
        "hosting-platform-remote-status",
        "hosting-platform-remote-events",
    ] {
        assert!(cli_main.contains(command), "cli dispatch missing {command}");
    }
    let cli = include_str!("../../asend-cli/src/hosting_remote_cli.rs");
    assert!(cli.contains(
        "hosting platform remote serve requires explicit enabled platform configuration"
    ));
    assert!(cli.contains("DEFAULT_HOSTING_REMOTE_OPS_TIMEOUT"));
    let local_hosting_cli = include_str!("../../asend-cli/src/hosting_cli.rs");
    assert!(
        !local_hosting_cli.contains("TcpListener") && !local_hosting_cli.contains("TcpStream"),
        "local platform ops CLI must remain network-free"
    );
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("HOSTING_OPS_ALPN") && !protocol.contains("asend-hosting/1"),
        "r2 protocol crate must not include hosting ops ALPN"
    );
}

#[test]
fn hosting_member_retrieval_content_stream_requires_local_commit_barrier() {
    let wire = include_str!("../../asend-kernel/src/hosting_wire.rs");
    for needle in [
        "MAX_HOSTING_CONTENT_CHUNK_BYTES",
        "MAX_HOSTING_CONTENT_FRAME",
        "HostingContentChunk",
        "HostingContentEnd",
        "HostingContentFrame",
        "encode_hosting_content_chunk",
        "encode_hosting_content_end",
        "decode_hosting_content_frame",
    ] {
        assert!(
            wire.contains(needle),
            "content stream codec missing {needle}"
        );
    }
    let remote = include_str!("../src/hosting_remote_ops.rs");
    for needle in [
        "HostingMemberServerConfig",
        "HostingMemberRetrieved",
        "process_hosting_remote_member_request",
        "serve_hosting_remote_member",
        "retrieve_hosting_member_object",
        "member_binding_from_group",
        "HostingRemoteMemberBinding",
        "HostingObjectRetrieveRequest",
        "HostingContentFrame::Chunk",
        "compute_final_digest",
        "blake3_32",
        "\"member_saved\": false",
        "\"saved_barrier\": outcome.saved_barrier",
        "FILE_COMMIT_BARRIER_REQUIRED",
    ] {
        assert!(
            remote.contains(needle),
            "member retrieval module missing {needle}"
        );
    }
    let app = include_str!("../src/app/hosting.rs");
    for needle in [
        "HostingRemoteLocalSaveRequest",
        "save_hosting_object_remote_local",
        "HOSTING_LOCAL_SAVE_FAILED",
        "HOSTING_LOCAL_SAVE_CONFLICT",
        "HOSTING_CONTENT_DIGEST_MISMATCH",
        "FILE_COMMIT_BARRIER_COMPLETED",
        "save_local_object",
    ] {
        assert!(app.contains(needle), "member local save missing {needle}");
    }
    let cli_main = include_str!("../../asend-cli/src/main.rs");
    for command in ["hosting-member-serve", "hosting-member-retrieve"] {
        assert!(cli_main.contains(command), "cli dispatch missing {command}");
    }
    let remote_cli = include_str!("../../asend-cli/src/hosting_remote_cli.rs");
    assert!(remote_cli.contains("save_hosting_object_remote_local"));
    assert!(remote_cli.contains("retrieve_hosting_member_object"));
    assert!(remote_cli.contains("member_saved={}"));
    assert!(remote_cli.contains("saved_barrier={}"));
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("HostingContentChunk") && !protocol.contains("hosting-member"),
        "r2 protocol crate must not include hosting member content streaming"
    );
}

#[test]
fn hosting_member_contribution_network_enforces_consent_bandwidth_and_stop() {
    let remote = include_str!("../../asend-kernel/src/hosting_remote.rs");
    for needle in [
        "device_owner_consent",
        "byte_count",
        "max_bandwidth_bps",
        "missing max_bandwidth_bps",
        "missing byte_count",
    ] {
        assert!(
            remote.contains(needle),
            "logical contribution contract missing {needle}"
        );
    }
    let wire = include_str!("../../asend-kernel/src/hosting_wire.rs");
    for needle in [
        "device_owner_consent",
        "byte_count",
        "max_bandwidth_bps",
        "push_bool(&mut body, 24,",
        "push_u64(&mut body, 25,",
        "push_u64(&mut body, 26,",
    ] {
        assert!(
            wire.contains(needle),
            "wire contribution fields missing {needle}"
        );
    }
    let ops = include_str!("../src/hosting_remote_ops.rs");
    for needle in [
        "process_hosting_remote_contribution_request",
        "send_hosting_remote_member_request",
        "HOSTING_CONTRIBUTION_CONSENT_REQUIRED",
        "record_hosting_contribution_upload",
        "stop_hosting_contribution",
        "\"kind\": \"contribution\"",
    ] {
        assert!(
            ops.contains(needle),
            "member contribution transport missing {needle}"
        );
    }
    let app = include_str!("../src/app/hosting.rs");
    assert!(app.contains("Some(contribution.max_bandwidth_bps)"));
    assert!(app.contains("HOSTING_BANDWIDTH_LIMIT_EXCEEDED"));
    assert!(app.contains("HOSTING_CONTRIBUTION_STOPPED"));
    assert!(app.contains("charge_hosting_bandwidth"));
    let main = include_str!("../../asend-cli/src/main.rs");
    for command in [
        "hosting-member-contribute-enable",
        "hosting-member-contribute-upload",
        "hosting-member-contribute-stop",
    ] {
        assert!(main.contains(command), "cli dispatch missing {command}");
    }
    let cli = include_str!("../../asend-cli/src/hosting_remote_cli.rs");
    assert!(cli.contains("send_hosting_remote_member_request"));
    assert!(cli.contains("hosting-member-contribute"));
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("HostingContribution"),
        "r2 protocol crate must not include contribution transport"
    );
}

#[test]
fn hosting_external_storage_review_gate_is_default_off_and_adds_no_dependency() {
    let adr = include_str!("../../../docs/adr/ADR-012-hosting-external-storage-review-gate.md");
    for needle in [
        "ND39",
        "HostingExternalStorageReview",
        "dependency",
        "license",
        "platforms",
        "binary_size_impact_bytes",
        "HOSTING_EXTERNAL_STORAGE_DISABLED",
        "HOSTING_STORAGE_REVIEW_UNPROVEN",
        "默认关闭",
        "不自动降级",
        "SAVED",
        "NOT_RUN",
        "可逆退出",
    ] {
        assert!(
            adr.contains(needle),
            "external storage review ADR missing guard {needle}"
        );
    }
    let domain = include_str!("../../asend-kernel/src/hosting.rs");
    for needle in [
        "HostingExternalStorageReview",
        "evaluate_hosting_external_storage_candidate",
        "ExternalStorageDisabled",
        "ExternalReviewUnproven",
        "HOSTING_EXTERNAL_STORAGE_DISABLED",
        "HOSTING_STORAGE_REVIEW_UNPROVEN",
        "binary_size_impact_bytes",
    ] {
        assert!(domain.contains(needle), "storage domain missing {needle}");
    }
    let app_mod = include_str!("../src/app/mod.rs");
    assert!(app_mod.contains("hosting_external_storage_enabled: false"));
    assert!(app_mod.contains("hosting_external_storage_review: None"));
    assert!(app_mod.contains("with_hosting_external_storage_enabled"));
    assert!(app_mod.contains("with_hosting_external_storage_review"));
    let app = include_str!("../src/app/hosting.rs");
    assert!(app.contains("evaluate_hosting_external_storage_candidate"));
    let kernel_manifest = include_str!("../../asend-kernel/Cargo.toml");
    let core_manifest = include_str!("../Cargo.toml");
    for manifest in [kernel_manifest, core_manifest] {
        for forbidden in [
            "aws-sdk",
            "opendal",
            "object_store",
            "reqwest",
            "google-cloud",
            "azure_storage",
        ] {
            assert!(
                !manifest.contains(forbidden),
                "external storage card must not add dependency {forbidden}"
            );
        }
    }
    let kernel_test = include_str!("../../asend-kernel/tests/hosting_external_storage_review.rs");
    let core_test = include_str!("../tests/hosting_external_storage_gate.rs");
    assert!(kernel_test.contains("ExternalStorageDisabled"));
    assert!(kernel_test.contains("ExternalReviewUnproven"));
    assert!(core_test.contains("HOSTING_EXTERNAL_STORAGE_DISABLED"));
    assert!(core_test.contains("HOSTING_STORAGE_REVIEW_UNPROVEN"));
}

#[test]
fn hosting_platform_control_independent_approval_stays_pure_and_not_frozen() {
    let adr =
        include_str!("../../../docs/adr/ADR-013-hosting-platform-control-independent-approval.md");
    for needle in [
        "HOST-46",
        "HostingPlatformControlApproval",
        "独立审批",
        "SELF_APPROVAL",
        "SCOPE_MISMATCH",
        "HOSTING_PLATFORM_CONTROL_APPROVAL_TIME_INVALID",
        "HOSTING_PLATFORM_CONTROL_APPROVAL_EXPIRED",
        "old_writer_isolated",
        "HOSTING_TAKEOVER_BLOCKED",
        "HOSTING_PLATFORM_CONTROL_NOT_FROZEN",
        "NOT_FROZEN",
        "权威查询",
        "NOT_RUN",
        "可逆退出",
    ] {
        assert!(
            adr.contains(needle),
            "platform control approval ADR missing guard {needle}"
        );
    }
    let approval = include_str!("../../asend-kernel/src/hosting_platform_approval.rs");
    for forbidden in [
        "std::net",
        "TcpStream",
        "std::fs",
        "rusqlite",
        "serde_json",
        "tokio",
    ] {
        assert!(
            !approval.contains(forbidden),
            "platform approval kernel module must stay pure without {forbidden}"
        );
    }
    for needle in [
        "HostingPlatformControlApproval",
        "HostingPlatformControlApprovalContext",
        "HostingPlatformControlApprovalError",
        "validate_hosting_platform_control_approval",
        "HOSTING_PLATFORM_CONTROL_APPROVAL_REQUIRED",
        "HOSTING_PLATFORM_CONTROL_APPROVAL_SELF_APPROVAL",
        "HOSTING_PLATFORM_CONTROL_APPROVAL_SCOPE_MISMATCH",
        "HOSTING_PLATFORM_CONTROL_APPROVAL_EXPIRED",
        "HOSTING_PLATFORM_CONTROL_APPROVAL_TIME_INVALID",
        "HOSTING_TAKEOVER_BLOCKED",
        "PLATFORM_CONTROL_TAKEOVER_BLOCKED",
    ] {
        assert!(
            approval.contains(needle),
            "platform approval module missing {needle}"
        );
    }
    let app = include_str!("../src/app/hosting.rs");
    for needle in [
        "HostingPlatformControlApprovalRequest",
        "request_platform_control_with_approval",
        "validate_hosting_platform_control_approval",
        "HostingPlatformControlApprovalError",
        "HOSTING_PLATFORM_CONTROL_NOT_FROZEN",
        "HOSTING_TAKEOVER_BLOCKED",
        "PlatformAccess",
    ] {
        assert!(
            app.contains(needle),
            "hosting app missing approval guard {needle}"
        );
    }
    let app_mod = include_str!("../src/app/mod.rs");
    assert!(app_mod.contains("HostingPlatformControlApprovalRequest"));
    let kernel_config = include_str!("../../asend-kernel/src/config.rs");
    assert!(kernel_config.contains("HOSTING_REMOTE_CONTROL_STATE: &str = \"NOT_FROZEN\""));
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("HostingPlatformControlApproval"),
        "protocol crate must not include platform control approval execution"
    );
    let kernel_test = include_str!("../../asend-kernel/tests/hosting_platform_approval.rs");
    let core_test = include_str!("../tests/hosting_platform_ops.rs");
    assert!(kernel_test.contains("HostingPlatformControlApprovalError::SelfApproval"));
    assert!(kernel_test.contains("HostingPlatformControlApprovalError::TakeoverBlocked"));
    assert!(core_test.contains("request_platform_control_with_approval"));
    assert!(core_test.contains("HOSTING_PLATFORM_CONTROL_APPROVAL_SCOPE_MISMATCH"));
    assert!(core_test.contains("HOSTING_PLATFORM_CONTROL_NOT_FROZEN"));
}

#[test]
fn hosting_member_retrieval_replay_audit_is_persisted_and_does_not_bypass_revocation() {
    let adr = include_str!("../../../docs/adr/ADR-014-hosting-member-retrieval-replay-audit.md");
    for needle in [
        "HOST-48",
        "hosting_remote_requests",
        "MemberAccess",
        "MEMBER_RETRIEVE_DELIVERED",
        "MEMBER_RETRIEVE_REPLAYED",
        "OPERATION_CONFLICT",
        "CLOCK_UNTRUSTED",
        "retrieve_hosting_object_for_replay",
        "HOSTING_ASSIGNMENT_REVOKED",
        "SAVED",
        "NOT_RUN",
        "可逆退出",
    ] {
        assert!(
            adr.contains(needle),
            "member retrieval replay ADR missing guard {needle}"
        );
    }
    let domain = include_str!("../../asend-kernel/src/hosting.rs");
    for needle in [
        "MemberAccess",
        "\"member_access\"",
        "\"member_access\" => Some(Self::MemberAccess)",
    ] {
        assert!(domain.contains(needle), "hosting domain missing {needle}");
    }
    let app = include_str!("../src/app/hosting.rs");
    for needle in [
        "retrieve_hosting_object_mode",
        "retrieve_hosting_object_for_replay",
        "if charge_bandwidth",
        "record_hosting_member_access",
        "MEMBER_RETRIEVE_DELIVERED",
        "MEMBER_RETRIEVE_REPLAYED",
    ] {
        assert!(
            app.contains(needle),
            "hosting app missing replay guard {needle}"
        );
    }
    let ops = include_str!("../src/hosting_remote_ops.rs");
    for needle in [
        "load_hosting_remote_request",
        "verify_replay",
        "CLOCK_UNTRUSTED",
        "OPERATION_CONFLICT",
        "retrieve_hosting_object_for_replay",
        "record_hosting_member_access",
    ] {
        assert!(
            ops.contains(needle),
            "member remote ops missing replay guard {needle}"
        );
    }
    let core_test = include_str!("../tests/hosting_remote_member.rs");
    assert!(core_test
        .contains("member_retrieval_replay_is_persisted_audited_no_double_bandwidth_and_still_checks_revocation"));
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("MemberAccess") && !protocol.contains("member_access"),
        "r2 protocol crate must not include member retrieval audit/replay events"
    );
}

#[test]
fn hosting_member_replay_and_delivery_audit_commit_in_one_transaction() {
    let adr = include_str!("../../../docs/adr/ADR-015-hosting-member-replay-audit-transaction.md");
    for needle in [
        "HOST-53",
        "save_remote_request_with_event",
        "hosting_remote_requests",
        "hosting_events",
        "OPERATION_CONFLICT",
        "TransactionBehavior::Immediate",
        "save_hosting_member_retrieval",
        "MEMBER_RETRIEVE_DELIVERED",
        "NOT_RUN",
        "可逆退出",
    ] {
        assert!(
            adr.contains(needle),
            "member replay/audit transaction ADR missing guard {needle}"
        );
    }
    let domain = include_str!("../../asend-kernel/src/hosting.rs");
    assert!(domain.contains("fn save_remote_request_with_event("));
    let store = include_str!("../../asend-store-sqlite/src/hosting_manager.rs");
    for needle in [
        "fn save_remote_request_with_event(",
        "TransactionBehavior::Immediate",
        "INSERT INTO hosting_events",
        "INSERT INTO hosting_remote_requests",
        "existing.verify_replay(&record)?",
    ] {
        assert!(
            store.contains(needle),
            "sqlite store missing atomic guard {needle}"
        );
    }
    let app = include_str!("../src/app/hosting.rs");
    for needle in [
        "save_hosting_member_retrieval",
        "save_remote_request_with_event",
        "MEMBER_RETRIEVE_DELIVERED",
    ] {
        assert!(
            app.contains(needle),
            "hosting app missing atomic guard {needle}"
        );
    }
    let ops = include_str!("../src/hosting_remote_ops.rs");
    assert!(ops.contains("save_hosting_member_retrieval"));
    let contract_test = include_str!("../../asend-store-sqlite/tests/hosting_contract.rs");
    assert!(contract_test.contains("memory_and_sqlite_remote_request_with_event_are_atomic"));
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("save_remote_request_with_event"),
        "r2 protocol crate must not include hosting replay transaction detail"
    );
}

#[test]
fn hosting_platform_remote_replay_and_audit_commit_in_one_transaction() {
    let adr =
        include_str!("../../../docs/adr/ADR-016-hosting-platform-ops-replay-audit-transaction.md");
    for needle in [
        "HOST-54",
        "save_remote_request_with_event",
        "save_hosting_platform_access_and_request",
        "PlatformAccess",
        "PLATFORM_STATUS_READ",
        "PLATFORM_EVENTS_READ",
        "OPERATION_CONFLICT",
        "NOT_RUN",
        "可逆退出",
    ] {
        assert!(
            adr.contains(needle),
            "platform ops replay/audit transaction ADR missing guard {needle}"
        );
    }
    let app = include_str!("../src/app/hosting.rs");
    for needle in [
        "save_hosting_platform_access_and_request",
        "save_remote_request_with_event",
        "HostingEventKind::PlatformAccess",
    ] {
        assert!(
            app.contains(needle),
            "hosting app missing platform atomic guard {needle}"
        );
    }
    let ops = include_str!("../src/hosting_remote_ops.rs");
    assert!(ops.contains("save_hosting_platform_access_and_request"));
    assert!(
        !ops.contains("record_platform_operator_access("),
        "platform remote ops must use the atomic audit+replay method"
    );
    let store = include_str!("../../asend-store-sqlite/src/hosting_manager.rs");
    assert!(store.contains("fn save_remote_request_with_event("));
    let contract_test = include_str!("../../asend-store-sqlite/tests/hosting_contract.rs");
    assert!(contract_test.contains("memory_and_sqlite_remote_request_with_event_are_atomic"));
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("save_hosting_platform_access_and_request"),
        "r2 protocol crate must not include hosting platform transaction detail"
    );
}

#[test]
fn hosting_remote_channels_limit_concurrent_connections() {
    let adr = include_str!("../../../docs/adr/ADR-017-hosting-remote-bounded-connections.md");
    for needle in [
        "HOST-56",
        "HOSTING_REMOTE_MAX_CONNECTIONS",
        "16",
        "Semaphore",
        "try_acquire_owned",
        "serve_hosting_remote_ops",
        "serve_hosting_remote_member",
        "NOT_RUN",
        "可逆退出",
    ] {
        assert!(
            adr.contains(needle),
            "bounded remote connections ADR missing guard {needle}"
        );
    }
    let config = include_str!("../../asend-kernel/src/config.rs");
    assert!(config.contains("HOSTING_REMOTE_MAX_CONNECTIONS: usize = 16"));
    let ops = include_str!("../src/hosting_remote_ops.rs");
    assert!(ops.contains("Semaphore::new(HOSTING_REMOTE_MAX_CONNECTIONS)"));
    assert_eq!(
        ops.matches("try_acquire_owned()").count(),
        2,
        "both remote serve loops must enforce bounded connection permits"
    );
    assert_eq!(
        ops.matches("let _slot = slot;").count(),
        2,
        "both spawned connection tasks must hold their permit"
    );
    let test = include_str!("../tests/hosting_remote_ops.rs");
    assert!(test.contains("remote_ops_bounds_concurrent_connections_and_recovers"));
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("HOSTING_REMOTE_MAX_CONNECTIONS")
            && !protocol.contains("Semaphore::new"),
        "r2 protocol crate must not include hosting remote connection limit"
    );
}

#[test]
fn hosting_remote_operations_serialize_concurrent_replay_checks() {
    let adr = include_str!(
        "../../../docs/adr/ADR-018-hosting-remote-concurrent-operation-serialization.md"
    );
    for needle in [
        "HOST-57",
        "hosting_remote_lock",
        "lock_hosting_remote_operation",
        "process_hosting_remote_ops_request",
        "process_hosting_remote_member_request",
        "HOSTING_VERSION_CONFLICT",
        "NOT_RUN",
        "可逆退出",
    ] {
        assert!(
            adr.contains(needle),
            "concurrent remote operation ADR missing guard {needle}"
        );
    }
    let app = include_str!("../src/app/mod.rs");
    assert!(app.contains("hosting_remote_lock: Arc<Mutex<()>>"));
    assert_eq!(
        app.matches("hosting_remote_lock: Arc::new(Mutex::new(()))")
            .count(),
        2,
        "both feature compositions must initialize the shared remote operation lock"
    );
    assert!(app.contains("pub(crate) fn lock_hosting_remote_operation"));
    let ops = include_str!("../src/hosting_remote_ops.rs");
    assert_eq!(
        ops.matches("app.lock_hosting_remote_operation()").count(),
        2,
        "both remote serve processors must hold the operation lock around replay checks"
    );
    let test = include_str!("../tests/hosting_remote_member.rs");
    assert!(
        test.contains("member_retrieval_concurrent_same_operation_is_idempotent_and_charged_once")
    );
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("hosting_remote_lock")
            && !protocol.contains("lock_hosting_remote_operation"),
        "r2 protocol crate must not include hosting remote operation lock"
    );
}

#[test]
fn hosting_platform_events_payload_avoids_post_commit_event_read_window() {
    let adr = include_str!("../../../docs/adr/ADR-019-hosting-remote-events-precheck-payload.md");
    for needle in [
        "HOST-58",
        "save_remote_request_with_event",
        "Option<u64>",
        "PlatformEventsRead",
        "PLATFORM_EVENTS_READ",
        "HOSTING_REMOTE_EVENT_NOT_PERSISTED",
        "NOT_RUN",
        "可逆退出",
    ] {
        assert!(
            adr.contains(needle),
            "events precheck ADR missing guard {needle}"
        );
    }
    let domain = include_str!("../../asend-kernel/src/hosting.rs");
    assert!(domain.contains("Result<Option<u64>, HostingError>"));
    let store = include_str!("../../asend-store-sqlite/src/hosting_manager.rs");
    for needle in [
        "let event_id = tx.last_insert_rowid();",
        "parse_u64(event_id, \"event_id\").map(Some)",
        "return Ok(None);",
    ] {
        assert!(
            store.contains(needle),
            "sqlite events contract missing {needle}"
        );
    }
    let app = include_str!("../src/app/hosting.rs");
    for needle in [
        "AppResult<Option<HostingEvent>>",
        "event.validate_stored()",
        "save_hosting_platform_access_and_request",
    ] {
        assert!(
            app.contains(needle),
            "hosting app missing events guard {needle}"
        );
    }
    let ops = include_str!("../src/hosting_remote_ops.rs");
    let precheck = ops
        .find("app.hosting_platform_events(&caller, config.tenant_id, config.event_limit)")
        .expect("events read must be pre-read before atomic save");
    let save = ops
        .find("app.save_hosting_platform_access_and_request(")
        .expect("platform events must use atomic save");
    assert!(
        precheck < save,
        "events payload pre-read must happen before atomic replay/audit save"
    );
    assert!(ops.contains("HOSTING_REMOTE_EVENT_NOT_PERSISTED"));
    let test = include_str!("../tests/hosting_remote_ops.rs");
    assert!(test.contains(
        "remote_events_read_fault_after_atomic_save_keeps_success_payload_and_single_audit"
    ));
    assert!(test.contains("remote_events_read_precheck_failure_persists_neither_replay_nor_audit"));
    let protocol = include_str!("../../asend-protocol/src/lib.rs");
    assert!(
        !protocol.contains("HOSTING_REMOTE_EVENT_NOT_PERSISTED"),
        "r2 protocol crate must not include hosting remote event persistence errors"
    );
}

#[test]
fn desktop_ui_sources_live_in_split_ui_tree_and_are_composed_by_manifest() {
    assert!(
        !PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/asend-desktop/assets")
            .exists(),
        "desktop crate must not contain a second frontend asset tree"
    );
    assert!(ui_root().join("README.md").is_file());
    assert!(ui_root().join("loader.mjs").is_file());
    assert!(ui_root().join("manifest.txt").is_file());
    let adr = include_str!("../../../docs/adr/ADR-020-ui-multi-platform-source-layout.md");
    for needle in [
        "HOST-59",
        "ui/manifest.txt",
        "build.rs",
        "apiRequest",
        "apps/desktop",
        "NOT_RUN",
        "可逆退出",
    ] {
        assert!(adr.contains(needle), "UI layout ADR missing guard {needle}");
    }
    let app_parts = ui_manifest_parts("app");
    let style_parts = ui_manifest_parts("style");
    let index_parts = ui_manifest_parts("index");
    assert_eq!(index_parts, vec!["desktop/index.html"]);
    assert_eq!(app_parts.len(), 11);
    assert!(app_parts.contains(&"shared/js/01-dom-dialog.js".to_string()));
    assert!(app_parts.contains(&"desktop/js/01-http-client.js".to_string()));
    assert!(!style_parts.is_empty());
    let loader = std::fs::read_to_string(ui_root().join("loader.mjs")).unwrap();
    assert!(loader.contains("manifest.txt"));
    assert!(
        !loader.contains("00-bootstrap.js"),
        "loader must not hardcode part lists"
    );
    let assets = include_str!("../../asend-desktop/src/assets.rs");
    assert!(assets.contains("include!(concat!(env!(\"OUT_DIR\"), \"/ui_assets.rs\"))"));
    let build = include_str!("../../asend-desktop/build.rs");
    assert!(build.contains("ui/manifest.txt"));
    assert!(build.contains("cargo:rerun-if-changed"));
    let app = ui_app_js();
    assert!(app.starts_with("(function () {\n"));
    assert!(app.trim_end().ends_with("})();"));
    assert_eq!(
        app.matches("apiRequest(").count(),
        58,
        "all desktop API calls must pass through the HTTP adapter boundary"
    );
    assert_eq!(
        app.matches("fetch(").count(),
        1,
        "only the desktop HTTP adapter may call fetch directly"
    );
    assert!(
        !app.contains("\"X-Asend-Token\": token"),
        "token header must be injected once in the HTTP adapter"
    );
    let css = ui_style_css();
    assert!(css.contains("#app{display:flex"));
    assert!(css.contains("settings-dialog-actions") || css.contains("settings-prefs"));
    let index = ui_index_html();
    assert!(index.contains("__ASEND_TOKEN__"));
    assert_eq!(
        std::fs::read_dir(ui_root().join("desktop/js"))
            .unwrap()
            .count(),
        10,
        "desktop JS should remain split by responsibility"
    );
    assert_eq!(
        std::fs::read_dir(ui_root().join("shared/js"))
            .unwrap()
            .count(),
        1,
        "only verified shared JS modules belong in shared/js"
    );
}
