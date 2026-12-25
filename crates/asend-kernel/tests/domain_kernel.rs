use std::time::{Duration, SystemTime};

use asend_kernel::config::MAX_FILE_BLOCK_BYTES;
use asend_kernel::{
    BindingState, BindingStore, FileError, FileManifest, Lifecycle, LoadControl, ManifestEntry,
    OperationRecord, OperationState, Subject, Subject as KernelSubject,
};

#[test]
fn subject_and_manifest_validation_stay_pure() {
    let local = KernelSubject::new([0x11; 16], [0x12; 16]);
    assert!(local.valid());
    assert_eq!(local.target_bytes()[..16], [0x11; 16]);
    assert!(!Subject::new([0; 16], [0x12; 16]).valid());

    let manifest = FileManifest::build(
        [0x21; 16],
        4096,
        vec![ManifestEntry::new(1, "file.bin", 12, 1).unwrap()],
    )
    .unwrap();
    assert_eq!(manifest.total_bytes, 12);
    assert_eq!(manifest.regular_entries().len(), 1);
    assert!(matches!(
        FileManifest::build(
            [0x21; 16],
            MAX_FILE_BLOCK_BYTES + 1,
            vec![ManifestEntry::new(1, "file.bin", 12, 1).unwrap()],
        ),
        Err(FileError::InvalidManifest(_))
    ));
    assert!(ManifestEntry::new(1, "../escape", 1, 1).is_err());
}

#[test]
fn authorization_and_lifecycle_models_need_no_transport() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(10_000);
    let mut bindings = BindingStore::new();
    assert_eq!(
        bindings
            .register_pending(
                [0x31; 16],
                [0x32; 16],
                [0x33; 32],
                now,
                now + Duration::from_secs(120)
            )
            .unwrap(),
        BindingState::Pending
    );
    bindings
        .activate_after_agree([0x33; 32], now, true)
        .unwrap();
    assert!(bindings.is_active([0x33; 32], now));
    bindings.revoke([0x33; 32]);
    assert!(bindings.revoked().contains(&[0x33; 32]));

    let load = LoadControl::new(4);
    let guard = load.budget.reserve_application([0x41; 16], 64).unwrap();
    assert_eq!(load.budget.snapshot().app_items, 1);
    drop(guard);
    assert_eq!(load.budget.snapshot().app_items, 0);
    load.begin_shutdown_at(now, Duration::from_secs(5)).unwrap();
    assert_eq!(load.lifecycle(), Lifecycle::Stopping);
    load.save_checkpoint().unwrap();
    let report = load.finish_shutdown_at(now).unwrap();
    assert_eq!(report.paused_unfinished, 0);
    assert!(!report.timed_out);
    load.reset_for_start().unwrap();
    assert_eq!(load.lifecycle(), Lifecycle::Running);
    let manifest_guard = load.budget.reserve_manifest(1).unwrap();
    assert_eq!(load.budget.snapshot().manifest_bytes, 1);
    drop(manifest_guard);
    assert_eq!(load.budget.snapshot().manifest_bytes, 0);
}

#[test]
fn operation_evidence_record_is_serde_strict_and_round_trips() {
    let record = OperationRecord {
        operation_id: "op-1".into(),
        kind: "file_send".into(),
        request_hash: "hash".into(),
        target: serde_json::json!({"path": "a.bin"}),
        stable_id: "stable".into(),
        state: OperationState::Saved,
        version: 2,
        remote_evidence: serde_json::json!({"saved": true}),
        result: serde_json::json!({"state": "SAVED"}),
        error: None,
        updated_ms: 100,
    };
    let value = serde_json::to_value(&record).unwrap();
    let decoded: OperationRecord = serde_json::from_value(value).unwrap();
    assert_eq!(decoded, record);
    let mut unknown = serde_json::to_value(&record).unwrap();
    unknown["extra"] = serde_json::json!(true);
    assert!(serde_json::from_value::<OperationRecord>(unknown).is_err());
}
