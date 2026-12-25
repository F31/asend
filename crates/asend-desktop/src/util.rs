use crate::prelude::*;

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn delivery_json(delivery: &DeliverySnapshot) -> serde_json::Value {
    serde_json::json!({
        "message": hex(&delivery.message_id),
        "state": format!("{:?}", delivery.state),
        "result": delivery.receipt_result,
        "endpoint": hex(&delivery.endpoint_id),
        "target_domain": hex(&delivery.target.domain_id),
        "target_peer": hex(&delivery.target.peer_id),
    })
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn valid_operation_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

pub(crate) fn decode_hex_exact(value: &str, bytes: usize) -> Option<Vec<u8>> {
    if value.len() != bytes * 2 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes);
    for chunk in value.as_bytes().chunks(2) {
        let pair = std::str::from_utf8(chunk).ok()?;
        out.push(u8::from_str_radix(pair, 16).ok()?);
    }
    Some(out)
}
