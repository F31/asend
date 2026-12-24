use std::path::PathBuf;

use asend_core::credit::{CreditError, CreditUpdate, CreditWindow, CREDIT_WINDOW};

fn credit_vectors() -> Vec<(u64, u64, u64, serde_json::Value)> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../reference/v0.10.1/contracts/test-vectors/credit.json");
    let text = std::fs::read_to_string(path).expect("read credit.json");
    serde_json::from_str(&text).expect("parse credit.json")
}

#[test]
fn credit_window_matches_contract_vectors() {
    let vectors = credit_vectors();
    assert_eq!(vectors.len(), 5);
    for (old, new, used, expected) in vectors {
        let mut window = CreditWindow::new(old);
        window.consume(used).unwrap();
        let result = window.grant(new);
        match expected {
            serde_json::Value::String(code) => {
                assert_eq!(code, "FLOW_ERROR");
                assert_eq!(result, Err(CreditError::FlowError));
                assert_eq!(window.limit(), old, "flow error must keep old limit");
            }
            other => {
                let limit = other.as_u64().expect("expected numeric limit");
                assert!(result.is_ok());
                assert_eq!(window.limit(), limit);
                assert_eq!(window.anomalies(), u64::from(limit == old && new < old));
            }
        }
    }
}

#[test]
fn credit_window_consumes_bytes_and_ignores_regressions() {
    let mut window = CreditWindow::new(12);
    assert_eq!(window.available(), 12);
    assert_eq!(window.grant(12), Ok(CreditUpdate::Equal));
    assert_eq!(window.grant(8), Ok(CreditUpdate::Regressed));
    assert_eq!(window.limit(), 12);
    assert_eq!(window.anomalies(), 1);
    assert_eq!(window.grant(18), Ok(CreditUpdate::Advanced));
    assert_eq!(window.limit(), 18);
    assert_eq!(window.consume(5), Ok(13));
    assert_eq!(window.used(), 5);
    assert_eq!(window.available(), 13);
    assert_eq!(window.consume(14), Err(CreditError::FlowError));
    assert_eq!(window.used(), 5);
    assert_eq!(
        window.grant(5 + CREDIT_WINDOW + 1),
        Err(CreditError::FlowError)
    );
    assert_eq!(window.grant(5 + CREDIT_WINDOW), Ok(CreditUpdate::Advanced));
}

#[test]
fn credit_window_rejects_overflow_in_grant_and_consume() {
    let mut window = CreditWindow::new(u64::MAX - 1);
    window.consume(u64::MAX - 1).unwrap();
    assert_eq!(window.grant(u64::MAX), Err(CreditError::FlowError));
    assert_eq!(window.limit(), u64::MAX - 1);

    let mut window = CreditWindow::new(u64::MAX);
    assert_eq!(window.consume(1), Ok(u64::MAX - 1));
    assert_eq!(window.consume(u64::MAX - 1), Ok(0));
    assert_eq!(window.consume(1), Err(CreditError::FlowError));
    assert_eq!(window.used(), u64::MAX);
}
