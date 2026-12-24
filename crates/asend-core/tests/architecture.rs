#[test]
fn storage_domain_types_do_not_depend_on_sqlite() {
    let types = include_str!("../src/storage/types.rs");
    assert!(!types.contains("rusqlite"));
    assert!(!types.contains("Connection"));
    assert!(!types.contains("PRAGMA"));
    assert!(!types.contains("CREATE TABLE"));
}
