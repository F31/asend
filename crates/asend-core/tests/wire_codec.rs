use std::collections::HashSet;
use std::path::PathBuf;

use asend_core::protocol::{decode_frame, decode_message, DecodeError, FrameStream, Message};
use serde::Deserialize;

#[derive(Deserialize)]
struct WireVector {
    id: String,
    hex: String,
    accept: bool,
}

fn wire_vectors() -> Vec<WireVector> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../reference/v0.10.1/contracts/test-vectors/wire.json");
    let text = std::fs::read_to_string(path).expect("read wire.json");
    serde_json::from_str(&text).expect("parse wire.json")
}

fn hex_to_bytes(hex: &str) -> Vec<u8> {
    assert!(hex.len().is_multiple_of(2), "hex must have even length");
    hex.as_bytes()
        .chunks(2)
        .map(|pair| {
            let s = std::str::from_utf8(pair).expect("ascii hex");
            u8::from_str_radix(s, 16).expect("valid hex")
        })
        .collect()
}

fn decode_bytes(bytes: &[u8]) -> Result<Message, DecodeError> {
    let frame = decode_frame(bytes)?;
    decode_message(&frame)
}

#[test]
fn all_contract_wire_vectors_match_judgement() {
    let vectors = wire_vectors();
    let mut seen = HashSet::new();
    for v in &vectors {
        assert!(seen.insert(v.id.clone()), "duplicate vector id {}", v.id);
        let bytes = hex_to_bytes(&v.hex);
        let result = decode_bytes(&bytes);
        assert_eq!(
            result.is_ok(),
            v.accept,
            "vector {} result {:?}",
            v.id,
            result
                .as_ref()
                .map(|m| format!("{m:?}"))
                .map_err(|e| e.to_string())
        );
        if v.id == "ping" {
            match result.as_ref().expect("ping") {
                Message::Ping(p) => assert_eq!(p.nonce, 7),
                other => panic!("ping decoded as {:?}", other),
            }
        }
        if v.id == "zero" {
            match result.as_ref().expect("zero") {
                Message::Ping(p) => assert_eq!(p.nonce, 0),
                other => panic!("zero decoded as {:?}", other),
            }
        }
        if v.id == "unknown" {
            match result.as_ref().expect("unknown") {
                Message::Ping(p) => assert_eq!(p.nonce, 7),
                other => panic!("unknown decoded as {:?}", other),
            }
        }
        if v.id == "credit" {
            match result.as_ref().expect("credit") {
                Message::Credit(c) => {
                    assert_eq!(c.stream_id, vec![1u8; 16]);
                    assert_eq!(c.limit, 6);
                }
                other => panic!("credit decoded as {:?}", other),
            }
        }
    }
    assert_eq!(vectors.len(), 12);
}

#[test]
fn fragmented_and_coalesced_frames_decode_without_residue() {
    let first = hex_to_bytes("00000006080512020807");
    let second = hex_to_bytes("00000006080612020807");
    let mut combined = first.clone();
    combined.extend_from_slice(&second);

    let mut stream = FrameStream::new();
    let mut out = Vec::new();
    for b in &combined {
        out.extend(stream.push(&[*b]).expect("fragment push"));
    }
    assert_eq!(out.len(), 2);
    assert!(stream.is_empty(), "no residual bytes");
    assert_eq!(out[0].frame_type, 5);
    assert_eq!(out[1].frame_type, 6);
    assert!(matches!(decode_message(&out[0]).expect("first"), Message::Ping(p) if p.nonce == 7));
    assert!(matches!(decode_message(&out[1]).expect("second"), Message::Pong(p) if p.nonce == 7));

    let mut stream = FrameStream::new();
    let out = stream.push(&combined).expect("coalesced push");
    assert_eq!(out.len(), 2);
    assert!(stream.is_empty());
}

#[test]
fn zero_length_frame_rejected() {
    assert!(matches!(
        decode_frame(&[0, 0, 0, 0]),
        Err(DecodeError::ZeroLength)
    ));
    let mut stream = FrameStream::new();
    assert!(matches!(
        stream.push(&[0, 0, 0, 0]),
        Err(DecodeError::ZeroLength)
    ));
}

#[test]
fn oversized_frame_rejected_from_prefix_before_allocation() {
    let prefix = 65537u32.to_be_bytes();
    assert!(matches!(
        decode_frame(&prefix),
        Err(DecodeError::FrameTooLarge(65537))
    ));
    let mut stream = FrameStream::new();
    assert!(matches!(
        stream.push(&prefix),
        Err(DecodeError::FrameTooLarge(65537))
    ));
}

#[test]
fn empty_input_waits_for_header_and_truncated_input_waits_for_bytes() {
    let mut stream = FrameStream::new();
    assert!(stream.push(&[]).expect("empty chunk").is_empty());
    let first = hex_to_bytes("00000006080512020807");
    assert!(stream.push(&first[..5]).expect("partial").is_empty());
    let out = stream.push(&first[5..]).expect("complete");
    assert_eq!(out.len(), 1);
    assert!(stream.is_empty());
}

#[test]
fn frame_rejects_reserved_fields_and_bad_outer_structure() {
    // Frame type=5, body=Ping nonce=7, plus reserved field 190 varint inside body.
    let reserved_body = hex_to_bytes("00000009080512050807f00b00");
    assert!(decode_bytes(&reserved_body).is_err());

    // Known Frame field 2 (body) with wrong wire type (varint).
    let wrong_outer_wire = hex_to_bytes("0000000408051000");
    assert!(decode_frame(&wrong_outer_wire).is_err());

    // Frame missing required type field.
    let missing_type = hex_to_bytes("0000000412020807");
    assert!(decode_frame(&missing_type).is_err());

    // Frame missing required body field.
    let missing_body = hex_to_bytes("000000020805");
    assert!(decode_frame(&missing_body).is_err());

    // Unknown frame type 99.
    assert!(matches!(
        decode_frame(&hex_to_bytes("00000006086312020807")),
        Err(DecodeError::UnknownFrameType(99))
    ));

    // Protobuf compiler-reserved field range 19000..=19999 in Frame.
    let proto_reserved = hex_to_bytes("0000000a080512020807c0a30900");
    assert!(decode_frame(&proto_reserved).is_err());

    // Invalid group wire type 3.
    let group_wire = hex_to_bytes("0000000408051b00");
    assert!(decode_frame(&group_wire).is_err());
}

#[test]
fn body_rejects_known_wire_mismatch_reserved_duplicates_and_overflow() {
    // Ping nonce field 1 with wrong wire type (length-delimited).
    assert!(matches!(
        decode_bytes(&hex_to_bytes("00000006080512020a00")),
        Err(DecodeError::IncorrectWireType { .. })
    ));

    // Ping missing required nonce, empty body.
    assert!(matches!(
        decode_bytes(&hex_to_bytes("0000000408051200")),
        Err(DecodeError::MissingRequiredField { .. })
    ));

    // Duplicate Ping nonce.
    assert!(matches!(
        decode_bytes(&hex_to_bytes("000000080805120408010802")),
        Err(DecodeError::DuplicateField { .. })
    ));

    // Reserved field 190 inside Ping.
    assert!(decode_bytes(&hex_to_bytes("00000009080512050807f00b00")).is_err());

    // Ping nonce overflows uint32.
    assert!(matches!(
        decode_bytes(&hex_to_bytes("0000000a08051206088080808010")),
        Err(DecodeError::VarintOverflow { .. })
    ));

    // Truncated Ping body.
    assert!(matches!(
        decode_bytes(&hex_to_bytes("000000050805120208")),
        Err(DecodeError::Truncated { .. })
    ));
}

#[test]
fn unknown_fields_of_valid_wire_types_are_skipped() {
    // Ping nonce=7 plus unknown field 2 varint, field 3 fixed64, field 4 len, field 5 fixed32.
    let body = "0807" // nonce
        .to_string()
        + "1001" // field 2 varint
        + "190100000000000000" // field 3 fixed64
        + "2202aabb" // field 4 len 2
        + "2d01020304"; // field 5 fixed32
    let body_len = body.len() / 2;
    let frame_len = 2 + 2 + body_len;
    let hex = format!("{frame_len:08x}080512{body_len:02x}{body}");
    let msg = decode_bytes(&hex_to_bytes(&hex)).expect("valid unknown fields");
    match msg {
        Message::Ping(p) => assert_eq!(p.nonce, 7),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn credit_and_bad_credit_presence_checks() {
    let credit = hex_to_bytes("00000018082b12140a10010101010101010101010101010101011006");
    match decode_bytes(&credit).expect("credit") {
        Message::Credit(c) => {
            assert_eq!(c.stream_id, vec![1u8; 16]);
            assert_eq!(c.limit, 6);
        }
        other => panic!("unexpected {other:?}"),
    }

    // Credit encoding says nothing about session negotiation; codec accepts encoding only.
    // Missing required limit (field 2): Frame type 43, body = stream_id only.
    let missing_limit = hex_to_bytes("00000016082b12120a1001010101010101010101010101010101");
    assert!(matches!(
        decode_bytes(&missing_limit),
        Err(DecodeError::MissingRequiredField { .. })
    ));
}

#[test]
fn missing_length_prefix_and_trailing_bytes_rejected() {
    // Only 3 bytes, no full length prefix.
    let mut stream = FrameStream::new();
    assert!(stream.push(&[0, 0, 6]).expect("waits").is_empty());
    assert!(decode_frame(&[0, 0, 6]).is_err());

    // Declared length 5 but 6 bytes present: stream emits one frame and leaves one byte as next prefix.
    let mut stream = FrameStream::new();
    let out = stream
        .push(&[0, 0, 0, 6, 8, 5, 18, 2, 8, 7, 0])
        .expect("one frame");
    assert_eq!(out.len(), 1);
    assert!(!stream.is_empty());

    // Complete frame slice with extra trailing bytes is rejected by strict single-frame entry.
    assert!(decode_frame(&[0, 0, 0, 2, 16, 0, 0, 0]).is_err());
}
