use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::{DataDir, DataDirError};
use asend_kernel::PersistError;
use asend_kernel::{BindingState, BindingStore};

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

fn active_store(domain: [u8; 16], peer: [u8; 16], endpoint: [u8; 32]) -> BindingStore {
    let now = SystemTime::now();
    let mut store = BindingStore::new();
    store
        .register_pending(domain, peer, endpoint, now, now + Duration::from_secs(300))
        .unwrap();
    store.activate_after_agree(endpoint, now, true).unwrap();
    store
}

fn set_readonly(path: &Path, readonly: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(readonly);
    std::fs::set_permissions(path, permissions).unwrap();
}

fn temp_leftovers(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| name.ends_with(".tmp"))
        .collect()
}

#[test]
fn binding_repository_checks_revision_and_corrupt_documents() {
    let dir = temp_dir("binding-repo-revision");
    let root = DataDir::open_writable(&dir).unwrap();
    assert!(matches!(
        DataDir::open_writable(&dir),
        Err(DataDirError::Locked(_))
    ));
    let repo = JsonBindingRepository::from_data_dir(&root);
    let initial = repo.load().unwrap();
    assert_eq!(initial.revision, 0);
    assert!(initial.store.is_empty());

    let store = active_store([0x11; 16], [0x22; 16], [0x33; 32]);
    let revision = repo.save(initial.revision, &store).unwrap();
    assert_eq!(revision, 1);
    let raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(repo.path()).unwrap()).unwrap();
    assert_eq!(raw["format_version"], 1);
    assert_eq!(raw["storage_revision"], 1);
    assert!(raw["bindings"].is_array());
    assert!(raw["revoked"].is_array());

    let loaded = repo.load().unwrap();
    assert_eq!(loaded.revision, 1);
    assert_eq!(
        loaded.store.state([0x33; 32], SystemTime::now()),
        Some(BindingState::Active)
    );

    let mut stale = store.clone();
    stale.revoke([0x33; 32]);
    assert!(matches!(
        repo.save(initial.revision, &stale),
        Err(PersistError::RevisionConflict {
            expected: 0,
            actual: 1,
            ..
        })
    ));
    assert_eq!(
        repo.load()
            .unwrap()
            .store
            .state([0x33; 32], SystemTime::now()),
        Some(BindingState::Active)
    );

    let revision = repo.save(loaded.revision, &stale).unwrap();
    assert_eq!(revision, 2);
    let loaded = repo.load().unwrap();
    assert_eq!(loaded.revision, 2);
    assert_eq!(loaded.store.state([0x33; 32], SystemTime::now()), None);
    assert!(loaded.store.revoked().contains(&[0x33; 32]));

    std::fs::write(repo.path(), b"{broken").unwrap();
    let before = std::fs::read(repo.path()).unwrap();
    assert!(matches!(repo.load(), Err(PersistError::Corrupt { .. })));
    assert!(matches!(
        repo.save(2, &BindingStore::new()),
        Err(PersistError::Corrupt { .. })
    ));
    assert_eq!(std::fs::read(repo.path()).unwrap(), before);

    std::fs::write(repo.path(), br#"{"format_version":1,"storage_revision":2}"#).unwrap();
    let before = std::fs::read(repo.path()).unwrap();
    assert!(matches!(repo.load(), Err(PersistError::Corrupt { .. })));
    assert!(matches!(
        repo.revoke([0x44; 32]),
        Err(PersistError::Corrupt { .. })
    ));
    assert_eq!(std::fs::read(repo.path()).unwrap(), before);

    std::fs::write(
        repo.path(),
        br#"{"format_version":2,"storage_revision":1,"bindings":[],"revoked":[]}"#,
    )
    .unwrap();
    let before = std::fs::read(repo.path()).unwrap();
    assert!(matches!(
        repo.load(),
        Err(PersistError::UnsupportedVersion {
            found: Some(2),
            expected: 1,
            ..
        })
    ));
    assert!(matches!(
        repo.revoke([0x44; 32]),
        Err(PersistError::UnsupportedVersion { .. })
    ));
    assert_eq!(std::fs::read(repo.path()).unwrap(), before);
    drop(root);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn binding_repository_read_only_write_failure_cleanup_and_restart_after_revoke() {
    let dir = temp_dir("binding-repo-readonly");
    let endpoint = [0x55; 32];
    {
        let root = DataDir::open_writable(&dir).unwrap();
        let repo = JsonBindingRepository::from_data_dir(&root);
        let initial = repo.load().unwrap();
        repo.save(
            initial.revision,
            &active_store([0x31; 16], [0x32; 16], endpoint),
        )
        .unwrap();
    }

    let reader = DataDir::open_read_only(&dir).unwrap();
    let read_only_repo = JsonBindingRepository::from_data_dir(&reader);
    let loaded = read_only_repo.load().unwrap();
    assert_eq!(
        loaded.store.state(endpoint, SystemTime::now()),
        Some(BindingState::Active)
    );
    assert!(matches!(
        read_only_repo.revoke(endpoint),
        Err(PersistError::ReadOnly(_))
    ));
    assert!(matches!(
        read_only_repo.save(loaded.revision, &BindingStore::new()),
        Err(PersistError::ReadOnly(_))
    ));
    drop(reader);

    let root = DataDir::open_writable(&dir).unwrap();
    let repo = JsonBindingRepository::from_data_dir(&root);
    let revoked = repo.revoke(endpoint).unwrap();
    assert!(revoked.store.revoked().contains(&endpoint));
    assert_eq!(revoked.store.state(endpoint, SystemTime::now()), None);
    assert!(revoked.revision >= 2);

    let second_endpoint = [0x66; 32];
    let mut with_second = revoked.store.clone();
    let now = SystemTime::now();
    with_second
        .register_pending(
            [0x41; 16],
            [0x42; 16],
            second_endpoint,
            now,
            now + Duration::from_secs(300),
        )
        .unwrap();
    with_second
        .activate_after_agree(second_endpoint, now, true)
        .unwrap();
    let saved = repo.save(revoked.revision, &with_second).unwrap();
    let before = std::fs::read(repo.path()).unwrap();
    set_readonly(repo.path(), true);
    let failed = repo.revoke(second_endpoint);
    assert!(
        matches!(
            failed,
            Err(PersistError::ReadOnly(_)) | Err(PersistError::PermissionDenied { .. })
        ),
        "failed={failed:?}"
    );
    assert_eq!(std::fs::read(repo.path()).unwrap(), before);
    assert!(temp_leftovers(&dir).is_empty());
    set_readonly(repo.path(), false);
    let loaded_after_failure = repo.load().unwrap();
    assert_eq!(loaded_after_failure.revision, saved);
    assert_eq!(
        loaded_after_failure
            .store
            .state(second_endpoint, SystemTime::now()),
        Some(BindingState::Active)
    );
    drop(root);

    let root = DataDir::open_writable(&dir).unwrap();
    let repo = JsonBindingRepository::from_data_dir(&root);
    let reloaded = repo.load().unwrap();
    assert!(reloaded.store.revoked().contains(&endpoint));
    assert_eq!(reloaded.store.state(endpoint, SystemTime::now()), None);
    assert_eq!(
        reloaded.store.state(second_endpoint, SystemTime::now()),
        Some(BindingState::Active)
    );
    drop(root);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn stale_runtime_snapshot_cannot_overwrite_newer_revoke_and_revokes_serialize() {
    let dir = temp_dir("binding-repo-runtime-exit");
    let root = DataDir::open_writable(&dir).unwrap();
    let repo = JsonBindingRepository::from_data_dir(&root);
    let mut store = active_store([0x11; 16], [0x22; 16], [0x31; 32]);
    store
        .register_pending(
            [0x12; 16],
            [0x23; 16],
            [0x32; 32],
            SystemTime::now(),
            SystemTime::now() + Duration::from_secs(300),
        )
        .unwrap();
    let revision = repo.save(repo.load().unwrap().revision, &store).unwrap();

    // A runtime keeps this snapshot across its lifetime.
    let runtime_snapshot = repo.load().unwrap();
    assert_eq!(runtime_snapshot.revision, revision);

    // Another adapter revokes one endpoint while the runtime is alive.
    let revoked = repo.revoke([0x31; 32]).unwrap();
    assert!(revoked.store.revoked().contains(&[0x31; 32]));
    assert_eq!(
        revoked.store.state([0x32; 32], SystemTime::now()),
        Some(BindingState::Pending)
    );

    // The runtime's old snapshot must not reintroduce the revoked endpoint.
    let mut runtime_store = runtime_snapshot.store.clone();
    runtime_store
        .register_pending(
            [0x13; 16],
            [0x24; 16],
            [0x33; 32],
            SystemTime::now(),
            SystemTime::now() + Duration::from_secs(300),
        )
        .unwrap();
    assert!(matches!(
        repo.save(runtime_snapshot.revision, &runtime_store),
        Err(PersistError::RevisionConflict {
            expected,
            actual,
            ..
        }) if expected == revision && actual == revoked.revision
    ));
    let after_exit = repo.load().unwrap();
    assert_eq!(after_exit.revision, revoked.revision);
    assert!(after_exit.store.revoked().contains(&[0x31; 32]));
    assert_eq!(after_exit.store.state([0x31; 32], SystemTime::now()), None);
    assert_eq!(after_exit.store.state([0x33; 32], SystemTime::now()), None);

    // Concurrent revocations through cloned repositories serialize and all persist.
    let endpoints = [[0x41; 32], [0x42; 32], [0x43; 32], [0x44; 32]];
    let mut seed = BindingStore::new();
    for (index, endpoint) in endpoints.iter().enumerate() {
        let base = 0x50 + index as u8;
        seed.register_pending(
            [base; 16],
            [base + 1; 16],
            *endpoint,
            SystemTime::now(),
            SystemTime::now() + Duration::from_secs(300),
        )
        .unwrap();
        seed.activate_after_agree(*endpoint, SystemTime::now(), true)
            .unwrap();
    }
    let current = repo.load().unwrap();
    let revision = repo.save(current.revision, &seed).unwrap();
    let handles: Vec<_> = endpoints
        .into_iter()
        .map(|endpoint| {
            let repo = repo.clone();
            std::thread::spawn(move || repo.revoke(endpoint).unwrap())
        })
        .collect();
    let mut revisions: Vec<u64> = handles
        .into_iter()
        .map(|handle| handle.join().unwrap().revision)
        .collect();
    revisions.sort_unstable();
    assert_eq!(
        revisions,
        vec![revision + 1, revision + 2, revision + 3, revision + 4]
    );
    let final_snapshot = repo.load().unwrap();
    for endpoint in endpoints {
        assert!(final_snapshot.store.revoked().contains(&endpoint));
        assert_eq!(
            final_snapshot.store.state(endpoint, SystemTime::now()),
            None
        );
    }
    drop(root);
    std::fs::remove_dir_all(&dir).unwrap();
}
