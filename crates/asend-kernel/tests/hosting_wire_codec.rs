use asend_kernel::{
    decode_hosting_remote_request, decode_hosting_remote_response, encode_hosting_remote_request,
    encode_hosting_remote_response, HostingRemoteAction, HostingRemoteChannel,
    HostingRemoteRequest, HostingRemoteResponse, HostingRemoteResultClass,
    HostingRemoteValidationError, HostingWireError, Subject,
    HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION, MAX_HOSTING_WIRE_FRAME,
};

fn frame(body: &[u8]) -> Vec<u8> {
    let mut bytes = (body.len() as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(body);
    bytes
}

fn sample_request() -> HostingRemoteRequest {
    HostingRemoteRequest {
        protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
        channel: HostingRemoteChannel::PlatformOps,
        request_id: [0x11; 16],
        operation_id: "remote-op-1".into(),
        request_digest: [0x22; 32],
        tenant_id: [0x33; 16],
        service_subject: Some(Subject::new([0x44; 16], [0x45; 16])),
        instance_generation: 2,
        caller_subject: Subject::new([0x46; 16], [0x47; 16]),
        caller_endpoint_id: [0x48; 32],
        caller_group_id: Some([0x81; 16]),
        caller_group_epoch: Some(4),
        action: HostingRemoteAction::PlatformForceTakeover,
        target_object_id: Some([0x91; 16]),
        target_assignment_id: Some([0x92; 16]),
        target_lease_id: Some([0x93; 16]),
        target_contribution_id: Some([0x94; 16]),
        expected_revision: Some(3),
        writer_generation: Some(5),
        deadline_ms: 1_100,
        expires_at_ms: 2_000,
        replay_nonce: [0x55; 16],
        old_writer_isolated: Some(true),
        device_owner_consent: None,
        byte_count: None,
        max_bandwidth_bps: None,
    }
}

#[test]
fn wire_request_roundtrip_and_strict_rejections() {
    let request = sample_request();
    let bytes = encode_hosting_remote_request(&request).unwrap();
    assert!(bytes.len() > 4);
    let prefix = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
    assert_eq!(prefix, bytes.len() - 4);
    assert_eq!(decode_hosting_remote_request(&bytes).unwrap(), request);

    let minimal = HostingRemoteRequest {
        service_subject: None,
        caller_group_id: None,
        caller_group_epoch: None,
        target_object_id: None,
        target_assignment_id: None,
        target_lease_id: None,
        target_contribution_id: None,
        expected_revision: None,
        writer_generation: None,
        old_writer_isolated: None,
        device_owner_consent: None,
        byte_count: None,
        max_bandwidth_bps: None,
        ..sample_request()
    };
    let minimal_bytes = encode_hosting_remote_request(&minimal).unwrap();
    assert_eq!(
        decode_hosting_remote_request(&minimal_bytes).unwrap(),
        minimal
    );

    assert_eq!(
        decode_hosting_remote_request(&bytes[..bytes.len() - 1]),
        Err(HostingWireError::Truncated {
            needed: bytes.len(),
            available: bytes.len() - 1,
        })
    );
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(
        decode_hosting_remote_request(&trailing),
        Err(HostingWireError::TrailingBytes(1))
    );
    assert_eq!(
        decode_hosting_remote_request(&[0, 0, 0]),
        Err(HostingWireError::MissingLengthPrefix)
    );
    let mut zero = bytes.clone();
    zero[..4].copy_from_slice(&0u32.to_be_bytes());
    assert_eq!(
        decode_hosting_remote_request(&zero),
        Err(HostingWireError::ZeroLength)
    );
    let mut huge = bytes.clone();
    huge[..4].copy_from_slice(&((MAX_HOSTING_WIRE_FRAME as u32) + 1).to_be_bytes());
    assert_eq!(
        decode_hosting_remote_request(&huge),
        Err(HostingWireError::FrameTooLarge {
            length: MAX_HOSTING_WIRE_FRAME + 1,
        })
    );

    let body = &bytes[4..];
    let mut unknown_body = body.to_vec();
    unknown_body.extend_from_slice(&[99, 1, 1]);
    assert_eq!(
        decode_hosting_remote_request(&frame(&unknown_body)),
        Err(HostingWireError::UnknownField(99))
    );

    let mut repeated_body = body.to_vec();
    repeated_body.extend_from_slice(body);
    assert_eq!(
        decode_hosting_remote_request(&frame(&repeated_body)),
        Err(HostingWireError::OutOfOrderField(1))
    );

    assert_eq!(
        decode_hosting_remote_request(&frame(&[1, 2, 0, 1])),
        Err(HostingWireError::MissingField(2))
    );

    assert_eq!(
        decode_hosting_remote_request(&frame(&[1, 1, 1])),
        Err(HostingWireError::WrongWireType {
            field: 1,
            expected: 2,
            actual: 1,
        })
    );

    let mut wrong_version = bytes.clone();
    wrong_version[7] = 2;
    assert_eq!(
        decode_hosting_remote_request(&wrong_version),
        Err(HostingWireError::UnsupportedVersion(2))
    );

    let mut bad_bool = bytes.clone();
    let bool_pos = bad_bool[4..]
        .windows(3)
        .position(|window| window == [23, 4, 1])
        .map(|pos| pos + 4 + 2)
        .expect("old_writer_isolated field");
    bad_bool[bool_pos] = 2;
    assert_eq!(
        decode_hosting_remote_request(&bad_bool),
        Err(HostingWireError::InvalidFieldValue { field: 23 })
    );

    let mut bad_action = bytes.clone();
    let action_pos = bad_action[4..]
        .windows(3)
        .position(|window| window[0] == 13 && window[1] == 1)
        .map(|pos| pos + 4 + 2)
        .expect("action field");
    bad_action[action_pos] = 99;
    assert_eq!(
        decode_hosting_remote_request(&bad_action),
        Err(HostingWireError::InvalidFieldValue { field: 13 })
    );

    let mut unsupported_encode = minimal.clone();
    unsupported_encode.protocol_version = 2;
    assert_eq!(
        encode_hosting_remote_request(&unsupported_encode),
        Err(HostingWireError::UnsupportedVersion(2))
    );
}

#[test]
fn wire_response_roundtrip_and_negative_vectors() {
    let unknown = HostingRemoteResponse::unknown([0x11; 16], "remote-op-1");
    let bytes = encode_hosting_remote_response(&unknown).unwrap();
    assert_eq!(decode_hosting_remote_response(&bytes).unwrap(), unknown);

    let success = HostingRemoteResponse {
        protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
        request_id: [0x12; 16],
        operation_id: "remote-op-2".into(),
        result: HostingRemoteResultClass::Success,
        result_code: "HOSTING_REMOTE_OK".into(),
        revision: Some(4),
        state: Some("PUBLISHED".into()),
        authoritative_query_required: false,
        public_payload: None,
    };
    let success_bytes = encode_hosting_remote_response(&success).unwrap();
    assert_eq!(
        decode_hosting_remote_response(&success_bytes).unwrap(),
        success
    );

    let rejected = HostingRemoteResponse::for_validation_error(
        &sample_request(),
        HostingRemoteValidationError::TakeoverBlocked,
    );
    let rejected_bytes = encode_hosting_remote_response(&rejected).unwrap();
    assert_eq!(
        decode_hosting_remote_response(&rejected_bytes).unwrap(),
        rejected
    );

    let invalid_utf8 = frame(
        &[
            &[1u8, 2, 0, 1][..],
            &[2u8, 5][..],
            &[0x11u8; 16][..],
            &[3u8, 7, 0, 1, 0xff][..],
            &[4u8, 1, 1][..],
            &[5u8, 7, 0, 2, b'O', b'K'][..],
            &[8u8, 4, 1][..],
        ]
        .concat(),
    );
    assert_eq!(
        decode_hosting_remote_response(&invalid_utf8),
        Err(HostingWireError::InvalidUtf8 { field: 3 })
    );

    let mut bad_result = success_bytes.clone();
    let result_pos = bad_result[4..]
        .windows(3)
        .position(|window| window[0] == 4 && window[1] == 1)
        .map(|pos| pos + 4 + 2)
        .expect("result field");
    bad_result[result_pos] = 9;
    assert_eq!(
        decode_hosting_remote_response(&bad_result),
        Err(HostingWireError::InvalidFieldValue { field: 4 })
    );

    let mut oversize_string = vec![3u8, 7];
    oversize_string.extend_from_slice(&1025u16.to_be_bytes());
    oversize_string.extend(std::iter::repeat_n(b'a', 1025));
    let body = [
        &[1u8, 2, 0, 1][..],
        &[2u8, 5][..],
        &[0x11u8; 16][..],
        &oversize_string[..],
        &[4u8, 1, 1][..],
        &[5u8, 7, 0, 2, b'O', b'K'][..],
        &[8u8, 4, 1][..],
    ]
    .concat();
    assert_eq!(
        decode_hosting_remote_response(&frame(&body)),
        Err(HostingWireError::FieldTooLarge { field: 3 })
    );
}

fn hex_to_bytes(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn golden_vectors_match_independent_field_layout() {
    let minimal = HostingRemoteRequest {
        service_subject: None,
        caller_group_id: None,
        caller_group_epoch: None,
        target_object_id: None,
        target_assignment_id: None,
        target_lease_id: None,
        target_contribution_id: None,
        expected_revision: None,
        writer_generation: None,
        old_writer_isolated: None,
        device_owner_consent: None,
        byte_count: None,
        max_bandwidth_bps: None,
        ..sample_request()
    };
    let request_hex = "000000d3010200010201010305111111111111111111111111111111110407000b72656d6f74652d6f702d310506222222222222222222222222222222222222222222222222222222222222222206053333333333333333333333333333333308030000000000000002090646464646464646464646464646464646474747474747474747474747474747470a0648484848484848484848484848484848484848484848484848484848484848480d01051403000000000000044c150300000000000007d0160555555555555555555555555555555555";
    let encoded = encode_hosting_remote_request(&minimal).unwrap();
    assert_eq!(encoded, hex_to_bytes(request_hex));
    assert_eq!(
        decode_hosting_remote_request(&hex_to_bytes(request_hex)).unwrap(),
        minimal
    );

    let unknown = HostingRemoteResponse::unknown([0x11; 16], "remote-op-1");
    let response_hex = "00000045010200010205111111111111111111111111111111110307000b72656d6f74652d6f702d3104010405070016484f5354494e475f524553554c545f554e4b4e4f574e080401";
    assert_eq!(
        encode_hosting_remote_response(&unknown).unwrap(),
        hex_to_bytes(response_hex)
    );
    assert_eq!(
        decode_hosting_remote_response(&hex_to_bytes(response_hex)).unwrap(),
        unknown
    );
}
