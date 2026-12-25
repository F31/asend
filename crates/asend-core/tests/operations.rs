use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::PersistError;
use asend_kernel::{BeginOutcome, NewOperation, OperationError, OperationState};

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

fn new_operation(id: &str, hash: &str, stable_id: &str) -> NewOperation {
    NewOperation {
        operation_id: id.to_string(),
        kind: "message_send".to_string(),
        request_hash: hash.to_string(),
        target: serde_json::json!({"endpoint": "33".repeat(32)}),
        stable_id: stable_id.to_string(),
        updated_ms: 100,
    }
}

fn set_readonly(path: &Path, readonly: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(readonly);
    std::fs::set_permissions(path, permissions).unwrap();
}

#[test]
fn operation_repository_begin_update_revision_conflict_and_corruption() {
    let dir = temp_dir("operations-revision");
    let root = DataDir::open_writable(&dir).unwrap();
    let repo = OperationRepository::from_data_dir(&root, "desktop-operations.json");
    assert!(repo.load().unwrap().operations.is_empty());

    let BeginOutcome::Created(created) = repo
        .begin(new_operation("op-1", &"aa".repeat(32), &"11".repeat(16)))
        .unwrap()
    else {
        panic!("expected created");
    };
    assert_eq!(created.state, OperationState::Prepared);
    assert_eq!(created.version, 1);
    assert!(created.remote_evidence.is_null());
    assert!(created.result.is_null());
    assert!(created.error.is_none());

    let raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(repo.path()).unwrap()).unwrap();
    assert_eq!(raw["format_version"], 1);
    assert_eq!(raw["storage_revision"], 1);
    assert_eq!(raw["operations"]["op-1"]["state"], "Prepared");
    assert_eq!(raw["operations"]["op-1"]["version"], 1);

    let BeginOutcome::Existing(existing) = repo
        .begin(new_operation("op-1", &"aa".repeat(32), &"11".repeat(16)))
        .unwrap()
    else {
        panic!("expected existing");
    };
    assert_eq!(existing, created);
    assert!(matches!(
        repo.begin(new_operation("op-1", &"bb".repeat(32), &"11".repeat(16))),
        Err(OperationError::Conflict { .. })
    ));
    assert!(repo.get("missing").unwrap().is_none());

    let running = repo
        .update("op-1", 1, |record| {
            record.state = OperationState::Running;
            record.updated_ms = 200;
        })
        .unwrap();
    assert_eq!(running.state, OperationState::Running);
    assert_eq!(running.version, 2);
    assert!(matches!(
        repo.update("op-1", 1, |record| {
            record.state = OperationState::Failed;
        }),
        Err(OperationError::VersionConflict {
            expected: 1,
            actual: 2,
            ..
        })
    ));
    assert_eq!(
        repo.get("op-1").unwrap().unwrap().state,
        OperationState::Running
    );

    let saved = repo
        .update("op-1", 2, |record| {
            record.state = OperationState::Saved;
            record.remote_evidence = serde_json::json!({"saved": true, "digest": "cc".repeat(32)});
            record.result = serde_json::json!({"transfer_id": "11".repeat(16), "state": "SAVED"});
            record.updated_ms = 300;
        })
        .unwrap();
    assert_eq!(saved.state, OperationState::Saved);
    assert_eq!(saved.version, 3);
    assert_eq!(saved.remote_evidence["saved"], true);
    assert_eq!(saved.result["state"], "SAVED");
    let raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(repo.path()).unwrap()).unwrap();
    assert_eq!(raw["storage_revision"], 3);

    std::fs::write(repo.path(), b"{broken").unwrap();
    let before = std::fs::read(repo.path()).unwrap();
    assert!(matches!(
        repo.load(),
        Err(OperationError::Storage(PersistError::Corrupt { .. }))
    ));
    assert!(matches!(
        repo.begin(new_operation("op-2", &"dd".repeat(32), &"22".repeat(16))),
        Err(OperationError::Storage(PersistError::Corrupt { .. }))
    ));
    assert!(matches!(
        repo.update("op-1", 3, |record| record.state = OperationState::Failed),
        Err(OperationError::Storage(PersistError::Corrupt { .. }))
    ));
    assert_eq!(std::fs::read(repo.path()).unwrap(), before);

    std::fs::write(
        repo.path(),
        br#"{"format_version":1,"storage_revision":1,"operations":{"op-1":{"operation_id":"other","kind":"message_send","request_hash":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","target":null,"stable_id":"11111111111111111111111111111111","state":"Prepared","version":1,"remote_evidence":null,"result":null,"error":null,"updated_ms":1}}}"#,
    )
    .unwrap();
    let before = std::fs::read(repo.path()).unwrap();
    assert!(matches!(
        repo.load(),
        Err(OperationError::Storage(PersistError::Corrupt { .. }))
    ));
    assert!(matches!(
        repo.begin(new_operation("op-2", &"dd".repeat(32), &"22".repeat(16))),
        Err(OperationError::Storage(PersistError::Corrupt { .. }))
    ));
    assert_eq!(std::fs::read(repo.path()).unwrap(), before);

    std::fs::write(
        repo.path(),
        br#"{"format_version":2,"storage_revision":1,"operations":{}}"#,
    )
    .unwrap();
    assert!(matches!(
        repo.load(),
        Err(OperationError::Storage(PersistError::UnsupportedVersion {
            found: Some(2),
            expected: 1,
            ..
        }))
    ));
    drop(root);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn operation_repository_serializes_concurrent_updates_and_preserves_write_failures() {
    let dir = temp_dir("operations-concurrent");
    let root = DataDir::open_writable(&dir).unwrap();
    let repo = OperationRepository::from_data_dir(&root, "desktop-operations.json");

    for index in 0..8 {
        let id = format!("op-{index}");
        let stable = format!("{:032x}", index + 1);
        let outcome = repo
            .begin(NewOperation {
                operation_id: id,
                kind: "file_send".to_string(),
                request_hash: format!("{:064x}", index + 10),
                target: serde_json::json!({"endpoint": "55".repeat(32)}),
                stable_id: stable,
                updated_ms: 1,
            })
            .unwrap();
        assert!(matches!(outcome, BeginOutcome::Created(_)));
    }

    let handles: Vec<_> = (0..8)
        .map(|index| {
            let repo = repo.clone();
            std::thread::spawn(move || {
                let id = format!("op-{index}");
                repo.update(&id, 1, |record| {
                    record.state = OperationState::Running;
                    record.updated_ms = 2;
                })
                .unwrap()
            })
        })
        .collect();
    for (index, handle) in handles.into_iter().enumerate() {
        let record = handle.join().unwrap();
        assert_eq!(record.operation_id, format!("op-{index}"));
        assert_eq!(record.state, OperationState::Running);
        assert_eq!(record.version, 2);
    }
    let store = repo.load().unwrap();
    assert_eq!(store.operations.len(), 8);
    for index in 0..8 {
        let record = &store.operations[&format!("op-{index}")];
        assert_eq!(record.state, OperationState::Running);
        assert_eq!(record.version, 2);
    }

    // Concurrent claims on the same operation: exactly one wins the version.
    let handles: Vec<_> = (0..4)
        .map(|index| {
            let repo = repo.clone();
            std::thread::spawn(move || {
                repo.update("op-0", 2, |record| {
                    record.state = OperationState::Saved;
                    record.result = serde_json::json!({"winner": index});
                })
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(
        results.iter().filter(|result| result.is_ok()).count(),
        1,
        "results={results:?}"
    );
    assert_eq!(
        results
            .iter()
            .filter(|result| matches!(result, Err(OperationError::VersionConflict { .. })))
            .count(),
        3
    );
    let saved = repo.get("op-0").unwrap().unwrap();
    assert_eq!(saved.state, OperationState::Saved);
    assert_eq!(saved.version, 3);

    let before = std::fs::read(repo.path()).unwrap();
    set_readonly(repo.path(), true);
    let failed = repo.begin(NewOperation {
        operation_id: "op-readonly".to_string(),
        kind: "message_send".to_string(),
        request_hash: "ee".repeat(32),
        target: serde_json::json!({}),
        stable_id: "ff".repeat(16),
        updated_ms: 3,
    });
    assert!(
        matches!(
            failed,
            Err(OperationError::Storage(PersistError::ReadOnly(_)))
                | Err(OperationError::Storage(
                    PersistError::PermissionDenied { .. }
                ))
        ),
        "failed={failed:?}"
    );
    assert_eq!(std::fs::read(repo.path()).unwrap(), before);
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "leftovers={leftovers:?}");
    set_readonly(repo.path(), false);
    drop(root);
    std::fs::remove_dir_all(&dir).unwrap();
}
