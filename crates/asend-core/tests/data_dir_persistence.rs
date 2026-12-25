use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::{DataDir, DataDirError};
use asend_core::persist::PersistentJson;
use asend_kernel::BindingStore;
use asend_kernel::PersistError;
use serde_json::json;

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

fn set_readonly(path: &Path, readonly: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(readonly);
    std::fs::set_permissions(path, permissions).unwrap();
}

#[test]
fn data_dir_rejects_second_writer_and_allows_read_only_access() {
    let dir = temp_dir("data-dir-lock");
    let writer = DataDir::open_writable(&dir).unwrap();
    assert!(writer.is_writable());
    assert_eq!(writer.root(), dir.as_path());

    assert!(matches!(
        DataDir::open_writable(&dir),
        Err(DataDirError::Locked(_))
    ));

    let reader = DataDir::open_read_only(&dir).unwrap();
    assert!(!reader.is_writable());
    let blocked = reader.json("state.json", 1);
    assert!(matches!(
        blocked.save(&json!({"value": 1})),
        Err(PersistError::ReadOnly(_))
    ));
    assert!(!dir.join("state.json").exists());

    drop(writer);
    let reopened = DataDir::open_writable(&dir).unwrap();
    assert!(reopened.is_writable());
    drop(reopened);

    let not_dir = dir.join("not-a-dir");
    std::fs::write(&not_dir, b"x").unwrap();
    assert!(matches!(
        DataDir::open_writable(&not_dir),
        Err(DataDirError::NotDirectory(_))
    ));
    assert!(matches!(
        DataDir::open_read_only(&not_dir),
        Err(DataDirError::NotDirectory(_))
    ));
    assert!(DataDir::open_read_only(&dir.join("missing")).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn writable_data_dir_cleans_only_stale_state_temp_files_after_lock() {
    let dir = temp_dir("data-dir-stale-temp");
    let stale_state = dir.join(".desktop-preferences.json.12345.0.tmp");
    let stale_identity = dir.join(".cert.der.77.1.tmp");
    std::fs::write(&stale_state, b"stale").unwrap();
    std::fs::write(&stale_identity, b"stale").unwrap();
    let keep_state = dir.join("desktop-preferences.json");
    let keep_user = dir.join("notes.txt");
    let keep_hidden = dir.join(".hidden");
    let keep_nonnumeric = dir.join(".state.json.abc.def.tmp");
    std::fs::write(&keep_state, b"current").unwrap();
    std::fs::write(&keep_user, b"user").unwrap();
    std::fs::write(&keep_hidden, b"hidden").unwrap();
    std::fs::write(&keep_nonnumeric, b"other").unwrap();

    let writer = DataDir::open_writable(&dir).unwrap();
    assert!(!stale_state.exists(), "stale state temp must be removed");
    assert!(
        !stale_identity.exists(),
        "stale identity temp must be removed"
    );
    assert!(keep_state.exists());
    assert!(keep_user.exists());
    assert!(keep_hidden.exists());
    assert!(keep_nonnumeric.exists());

    // A blocked second writer must not clean temp files while the owner is active.
    let active_temp = dir.join(".state.json.99.3.tmp");
    std::fs::write(&active_temp, b"active").unwrap();
    assert!(matches!(
        DataDir::open_writable(&dir),
        Err(DataDirError::Locked(_))
    ));
    assert!(active_temp.exists());
    drop(writer);

    let reopened = DataDir::open_writable(&dir).unwrap();
    assert!(!active_temp.exists());
    drop(reopened);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn persistent_json_writes_versioned_revisioned_file_and_strips_metadata() {
    let dir = temp_dir("persist-version");
    let file = PersistentJson::new(&dir, "state.json", 1);
    assert_eq!(file.load_value().unwrap(), None);

    file.save(&json!({"value": 1})).unwrap();
    let raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(file.path()).unwrap()).unwrap();
    assert_eq!(raw["format_version"], 1);
    assert_eq!(raw["storage_revision"], 1);
    assert_eq!(raw["value"], 1);
    assert_eq!(file.load_value().unwrap(), Some(json!({"value": 1})));

    file.save(&json!({"value": 2})).unwrap();
    let raw: serde_json::Value =
        serde_json::from_slice(&std::fs::read(file.path()).unwrap()).unwrap();
    assert_eq!(raw["storage_revision"], 2);
    assert_eq!(file.load_value().unwrap(), Some(json!({"value": 2})));

    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "leftovers={leftovers:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn persistent_json_rejects_corrupt_missing_and_unknown_versions_without_overwrite() {
    let dir = temp_dir("persist-corrupt");
    let file = PersistentJson::new(&dir, "state.json", 1);
    std::fs::write(file.path(), b"{not json").unwrap();
    let before = std::fs::read(file.path()).unwrap();
    assert!(matches!(
        file.load_value(),
        Err(PersistError::Corrupt { .. })
    ));
    assert!(matches!(
        file.save(&json!({"value": 3})),
        Err(PersistError::Corrupt { .. })
    ));
    assert_eq!(std::fs::read(file.path()).unwrap(), before);

    std::fs::write(file.path(), br#"{"value":1,"storage_revision":1}"#).unwrap();
    assert!(matches!(
        file.load_value(),
        Err(PersistError::UnsupportedVersion { found: None, .. })
    ));
    assert!(matches!(
        file.save(&json!({"value": 3})),
        Err(PersistError::UnsupportedVersion { found: None, .. })
    ));

    std::fs::write(
        file.path(),
        br#"{"format_version":2,"storage_revision":1,"value":1}"#,
    )
    .unwrap();
    assert!(matches!(
        file.load_value(),
        Err(PersistError::UnsupportedVersion { found: Some(2), .. })
    ));

    std::fs::write(
        file.path(),
        br#"{"format_version":1,"storage_revision":1,"value":1}"#,
    )
    .unwrap();
    assert_eq!(file.load_value().unwrap(), Some(json!({"value": 1})));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn persistent_json_rejects_revision_conflict_and_readonly_target() {
    let dir = temp_dir("persist-revision");
    let file = PersistentJson::new(&dir, "state.json", 1);
    assert_eq!(file.save_checked(&json!({"value": 1}), 0).unwrap(), 1);
    assert!(matches!(
        file.save_checked(&json!({"value": 2}), 0),
        Err(PersistError::RevisionConflict {
            expected: 0,
            actual: 1,
            ..
        })
    ));
    assert_eq!(file.save_checked(&json!({"value": 2}), 1).unwrap(), 2);
    assert_eq!(file.load_value().unwrap(), Some(json!({"value": 2})));

    let before = std::fs::read(file.path()).unwrap();
    set_readonly(&file.path(), true);
    assert!(matches!(
        file.save(&json!({"value": 3})),
        Err(PersistError::ReadOnly(_))
    ));
    assert_eq!(std::fs::read(file.path()).unwrap(), before);
    set_readonly(&file.path(), false);

    let missing_root = dir.join("missing-root");
    let blocked = PersistentJson::new(&missing_root, "state.json", 1);
    assert!(blocked.save(&json!({"value": 1})).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn persistent_json_concurrent_writers_use_unique_temp_files_and_leave_valid_state() {
    let dir = temp_dir("persist-concurrent");
    let handles: Vec<_> = (0..8)
        .map(|index| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                let file = PersistentJson::new(&dir, "state.json", 1);
                file.save(&json!({"writer": index})).unwrap();
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    let file = PersistentJson::new(&dir, "state.json", 1);
    let value = file.load_value().unwrap().unwrap();
    assert!(value["writer"].as_u64().is_some());
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "leftovers={leftovers:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn binding_store_uses_versioned_atomic_persistence() {
    let dir = temp_dir("binding-persist");
    let path = dir.join("bindings.json");
    let repo = JsonBindingRepository::from_path(&path);
    repo.save(0, &BindingStore::new()).unwrap();
    let raw: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(raw["format_version"], 1);
    assert_eq!(raw["storage_revision"], 1);
    assert!(raw["bindings"].is_array());
    assert!(raw["revoked"].is_array());
    let loaded = repo.load().unwrap();
    assert_eq!(loaded.revision, 1);
    assert!(loaded.store.is_empty());

    std::fs::write(&path, b"{broken").unwrap();
    let before = std::fs::read(&path).unwrap();
    assert!(repo.load().is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::remove_dir_all(&dir).unwrap();
}
