use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use asend_kernel::config::HOSTING_SCHEMA_VERSION;
use asend_kernel::{
    HostNode, HostingError, HostingNodeState, HostingProviderKind, HostingRemoteRequestRecord,
    HostingRemoteResultClass, HostingRepository, Subject,
};
use asend_store_sqlite::HostingManager;
use rusqlite::Connection;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "asend-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn record(
    tenant: [u8; 16],
    operation_id: &str,
    digest_byte: u8,
    nonce_byte: u8,
    created_ms: u64,
) -> HostingRemoteRequestRecord {
    HostingRemoteRequestRecord {
        tenant_id: tenant,
        operation_id: operation_id.into(),
        request_id: [0x11; 16],
        request_digest: [digest_byte; 32],
        replay_nonce: [nonce_byte; 16],
        result: HostingRemoteResultClass::Success,
        result_code: "HOSTING_REMOTE_OK".into(),
        revision: Some(1),
        state: Some("PUBLISHED".into()),
        created_ms,
        expires_at_ms: created_ms + 60_000,
    }
}

fn sample_node() -> HostNode {
    HostNode {
        node_id: [0x31; 16],
        endpoint_id: [0x32; 32],
        service_subject: Subject::new([0x33; 16], [0x34; 16]),
        provider_kind: HostingProviderKind::SelfHosted,
        tenant_id: None,
        instance_generation: 1,
        capabilities: vec!["storage".into()],
        state: HostingNodeState::Registered,
        last_seen_ms: 1_000,
        revision: 1,
        operation_id: "node-op-1".into(),
        created_ms: 1_000,
        updated_ms: 1_000,
    }
}

#[test]
fn remote_request_replay_is_persistent_idempotent_and_clock_safe() {
    let dir = temp_dir("hosting-replay");
    let db = dir.join("hosting.sqlite");
    let tenant = [0x33; 16];
    let original = record(tenant, "remote-op-1", 0x22, 0x55, 1_000);
    {
        let manager = HostingManager::open(&db).unwrap();
        manager.save_remote_request(&original).unwrap();
        assert_eq!(
            manager.load_remote_request(tenant, "remote-op-1").unwrap(),
            Some(original.clone())
        );
        // Exact idempotent replay and a later-clock replay both return the
        // original record without overwriting its first-seen timestamp.
        manager.save_remote_request(&original).unwrap();
        let mut replay_later = original.clone();
        replay_later.created_ms += 100;
        replay_later.expires_at_ms += 100;
        manager.save_remote_request(&replay_later).unwrap();
        assert_eq!(
            manager.load_remote_request(tenant, "remote-op-1").unwrap(),
            Some(original.clone())
        );
        // Same operation id, different request digest/identity is a conflict.
        let mut different_digest = original.clone();
        different_digest.request_digest = [0x23; 32];
        assert_eq!(
            manager.save_remote_request(&different_digest),
            Err(HostingError::OperationConflict)
        );
        let mut different_request = original.clone();
        different_request.request_id = [0x12; 16];
        assert_eq!(
            manager.save_remote_request(&different_request),
            Err(HostingError::OperationConflict)
        );
        // Reusing the same nonce for another operation in the same tenant is a
        // replay conflict.
        let same_nonce = record(tenant, "remote-op-2", 0x24, 0x55, 1_001);
        assert_eq!(
            manager.save_remote_request(&same_nonce),
            Err(HostingError::OperationConflict)
        );
        // Another tenant is isolated and may use its own operation/nonce space.
        let other_tenant = record([0x44; 16], "remote-op-1", 0x22, 0x55, 1_000);
        manager.save_remote_request(&other_tenant).unwrap();
        assert_eq!(
            manager
                .load_remote_request([0x44; 16], "remote-op-1")
                .unwrap(),
            Some(other_tenant)
        );
        assert_eq!(
            manager.load_remote_request(tenant, "missing-op").unwrap(),
            None
        );
        // A clock rollback cannot replay or overwrite state.
        let mut rolled_back = original.clone();
        rolled_back.created_ms = 999;
        rolled_back.expires_at_ms = 60_999;
        assert_eq!(
            manager.save_remote_request(&rolled_back),
            Err(HostingError::ClockUntrusted)
        );
        assert_eq!(
            manager.load_remote_request(tenant, "remote-op-1").unwrap(),
            Some(original.clone())
        );
        // Invalid records are rejected before touching storage.
        let mut zero_tenant = original.clone();
        zero_tenant.tenant_id = [0; 16];
        assert!(matches!(
            manager.save_remote_request(&zero_tenant),
            Err(HostingError::InvalidRequest(_))
        ));
        let mut empty_op = original.clone();
        empty_op.operation_id.clear();
        assert!(matches!(
            manager.save_remote_request(&empty_op),
            Err(HostingError::InvalidRequest(_))
        ));
    }
    let reopened = HostingManager::open(&db).unwrap();
    assert_eq!(
        reopened.load_remote_request(tenant, "remote-op-1").unwrap(),
        Some(original.clone())
    );
    assert_eq!(reopened.save_remote_request(&original), Ok(()));
    let read_only = HostingManager::open_read_only(&db).unwrap();
    assert_eq!(
        read_only
            .load_remote_request(tenant, "remote-op-1")
            .unwrap(),
        Some(original)
    );
    assert!(matches!(
        read_only.save_remote_request(&record(tenant, "ro-op", 0x25, 0x56, 2_000)),
        Err(HostingError::ReadOnly)
    ));
    drop(read_only);
    drop(reopened);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn hosting_schema_v1_migrates_explicitly_to_v2_preserving_data() {
    assert_eq!(HOSTING_SCHEMA_VERSION, 2);
    let dir = temp_dir("hosting-migrate-v1");
    let db = dir.join("hosting.sqlite");
    let node = sample_node();
    {
        let manager = HostingManager::open(&db).unwrap();
        manager.save_node(&node).unwrap();
    }
    {
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch("DROP TABLE hosting_remote_requests;")
            .unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
    }
    let read_only_before = std::fs::read(&db).unwrap();
    assert!(matches!(
        HostingManager::open_read_only(&db),
        Err(HostingError::SchemaUnsupported {
            found: 1,
            expected: 2
        })
    ));
    assert_eq!(std::fs::read(&db).unwrap(), read_only_before);

    let migrated = HostingManager::open(&db).unwrap();
    assert_eq!(
        migrated.load_node(node.node_id).unwrap(),
        Some(node.clone())
    );
    assert_eq!(
        migrated
            .load_remote_request([0x33; 16], "remote-op-1")
            .unwrap(),
        None
    );
    let record = record([0x33; 16], "remote-op-1", 0x22, 0x55, 1_000);
    migrated.save_remote_request(&record).unwrap();
    drop(migrated);
    {
        let conn = Connection::open(&db).unwrap();
        let version: u32 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 2);
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='hosting_remote_requests'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
    }
    let read_only = HostingManager::open_read_only(&db).unwrap();
    assert_eq!(
        read_only
            .load_remote_request([0x33; 16], "remote-op-1")
            .unwrap(),
        Some(record)
    );
    assert_eq!(read_only.load_node(node.node_id).unwrap(), Some(node));
    drop(read_only);

    // Unknown versions and partial unversioned schemas stay rejected and
    // byte-for-byte unchanged.
    let unknown_path = dir.join("unknown.sqlite");
    drop(HostingManager::open(&unknown_path).unwrap());
    {
        let conn = Connection::open(&unknown_path).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
    }
    let before_unknown = std::fs::read(&unknown_path).unwrap();
    assert!(matches!(
        HostingManager::open(&unknown_path),
        Err(HostingError::SchemaUnsupported {
            found: 99,
            expected: 2
        })
    ));
    assert_eq!(std::fs::read(&unknown_path).unwrap(), before_unknown);

    let partial_path = dir.join("partial.sqlite");
    {
        let conn = Connection::open(&partial_path).unwrap();
        conn.execute_batch("CREATE TABLE hosting_nodes (node_id BLOB PRIMARY KEY);")
            .unwrap();
    }
    let before_partial = std::fs::read(&partial_path).unwrap();
    assert!(matches!(
        HostingManager::open(&partial_path),
        Err(HostingError::SchemaUnsupported {
            found: 0,
            expected: 2
        })
    ));
    assert_eq!(std::fs::read(&partial_path).unwrap(), before_partial);

    // A malformed v1 database (missing required v1 tables) is rejected without
    // migrating or modifying it.
    let malformed_path = dir.join("malformed-v1.sqlite");
    {
        let conn = Connection::open(&malformed_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE hosting_nodes (node_id BLOB PRIMARY KEY);
             PRAGMA user_version=1;",
        )
        .unwrap();
    }
    let before_malformed = std::fs::read(&malformed_path).unwrap();
    assert!(matches!(
        HostingManager::open(&malformed_path),
        Err(HostingError::Storage(_))
    ));
    assert_eq!(std::fs::read(&malformed_path).unwrap(), before_malformed);

    std::fs::remove_dir_all(&dir).unwrap();
}
