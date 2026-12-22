use std::collections::HashSet;
use std::path::PathBuf;

use serde::Deserialize;

#[derive(Deserialize)]
struct WireVector {
    id: String,
    hex: String,
    accept: bool,
}

fn load_vectors() -> Vec<WireVector> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../reference/v0.10.1/contracts/test-vectors/wire.json");
    let text = std::fs::read_to_string(&path).expect("read wire.json");
    serde_json::from_str(&text).expect("parse wire.json")
}

#[test]
fn loads_unique_ids_and_expected_accept_counts() {
    let vectors = load_vectors();
    let ids: HashSet<&str> = vectors.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(vectors.len(), 12, "wire vector count");
    assert_eq!(ids.len(), 12, "wire ids unique");
    assert_eq!(vectors.iter().filter(|v| v.accept).count(), 4, "accept");
    assert_eq!(vectors.iter().filter(|v| !v.accept).count(), 8, "reject");
    assert!(vectors.iter().all(|v| !v.hex.is_empty()), "hex present");
}
