use asend_kernel::{
    validate_hosting_remote_request, validate_hosting_remote_response, HostingRemoteAction,
    HostingRemoteChannel, HostingRemoteMemberBinding, HostingRemoteRequest, HostingRemoteResponse,
    HostingRemoteResultClass, HostingRemoteValidationContext, HostingRemoteValidationError,
    Subject, HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
};

fn platform_request() -> HostingRemoteRequest {
    HostingRemoteRequest {
        protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
        channel: HostingRemoteChannel::PlatformOps,
        request_id: [0x11; 16],
        operation_id: "remote-op-1".into(),
        request_digest: [0x22; 32],
        tenant_id: [0x33; 16],
        service_subject: Some(Subject::new([0x44; 16], [0x45; 16])),
        instance_generation: 2,
        caller_subject: Subject::new([0x44; 16], [0x45; 16]),
        caller_endpoint_id: [0x46; 32],
        caller_group_id: None,
        caller_group_epoch: None,
        action: HostingRemoteAction::PlatformStatusRead,
        target_object_id: None,
        target_assignment_id: None,
        target_lease_id: None,
        target_contribution_id: None,
        expected_revision: None,
        writer_generation: None,
        deadline_ms: 1_100,
        expires_at_ms: 2_000,
        replay_nonce: [0x55; 16],
        old_writer_isolated: None,
        device_owner_consent: None,
        byte_count: None,
        max_bandwidth_bps: None,
    }
}

fn platform_context() -> HostingRemoteValidationContext {
    HostingRemoteValidationContext {
        now_ms: 1_000,
        expected_tenant_id: Some([0x33; 16]),
        expected_service_subject: Some(Subject::new([0x44; 16], [0x45; 16])),
        current_instance_generation: 2,
        member_binding: None,
        target_revision: None,
        target_writer_generation: None,
    }
}

fn member_request(action: HostingRemoteAction) -> HostingRemoteRequest {
    HostingRemoteRequest {
        protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
        channel: HostingRemoteChannel::MemberContent,
        request_id: [0x61; 16],
        operation_id: "member-op-1".into(),
        request_digest: [0x62; 32],
        tenant_id: [0x33; 16],
        service_subject: None,
        instance_generation: 2,
        caller_subject: Subject::new([0x71; 16], [0x72; 16]),
        caller_endpoint_id: [0x73; 32],
        caller_group_id: Some([0x81; 16]),
        caller_group_epoch: Some(4),
        action,
        target_object_id: Some([0x91; 16]),
        target_assignment_id: Some([0x92; 16]),
        target_lease_id: None,
        target_contribution_id: Some([0x93; 16]),
        expected_revision: Some(3),
        writer_generation: Some(2),
        deadline_ms: 1_100,
        expires_at_ms: 2_000,
        replay_nonce: [0x74; 16],
        old_writer_isolated: None,
        device_owner_consent: None,
        byte_count: None,
        max_bandwidth_bps: None,
    }
}

fn member_context() -> HostingRemoteValidationContext {
    HostingRemoteValidationContext {
        now_ms: 1_000,
        expected_tenant_id: None,
        expected_service_subject: None,
        current_instance_generation: 2,
        member_binding: Some(HostingRemoteMemberBinding {
            group_id: [0x81; 16],
            group_epoch: 4,
            subject: Subject::new([0x71; 16], [0x72; 16]),
            endpoint_id: [0x73; 32],
            active: true,
        }),
        target_revision: Some(3),
        target_writer_generation: Some(2),
    }
}

#[test]
fn logical_platform_request_validates_and_rejects_bad_boundaries() {
    let request = platform_request();
    let context = platform_context();
    assert_eq!(validate_hosting_remote_request(&request, &context), Ok(()));

    let mut bad = request.clone();
    bad.protocol_version = 2;
    assert_eq!(
        validate_hosting_remote_request(&bad, &context),
        Err(HostingRemoteValidationError::UnsupportedVersion)
    );
    assert_eq!(
        HostingRemoteValidationError::UnsupportedVersion.result_code(),
        "HOSTING_REMOTE_VERSION_UNSUPPORTED"
    );

    let mut bad = request.clone();
    bad.request_id = [0; 16];
    assert!(matches!(
        validate_hosting_remote_request(&bad, &context),
        Err(HostingRemoteValidationError::InvalidRequest(_))
    ));

    let mut bad = request.clone();
    bad.operation_id = String::new();
    assert!(matches!(
        validate_hosting_remote_request(&bad, &context),
        Err(HostingRemoteValidationError::InvalidRequest(_))
    ));

    let mut bad = request.clone();
    bad.replay_nonce = [0; 16];
    assert!(matches!(
        validate_hosting_remote_request(&bad, &context),
        Err(HostingRemoteValidationError::InvalidRequest(_))
    ));

    let mut bad = request.clone();
    bad.channel = HostingRemoteChannel::MemberContent;
    assert!(matches!(
        validate_hosting_remote_request(&bad, &context),
        Err(HostingRemoteValidationError::InvalidRequest(_))
    ));

    let mut bad = request.clone();
    bad.tenant_id = [0x34; 16];
    assert_eq!(
        validate_hosting_remote_request(&bad, &context),
        Err(HostingRemoteValidationError::TenantMismatch)
    );
    assert_eq!(
        HostingRemoteValidationError::TenantMismatch.result_code(),
        "HOSTING_TENANT_MISMATCH"
    );

    let mut bad = request.clone();
    bad.service_subject = Some(Subject::new([0x47; 16], [0x48; 16]));
    assert_eq!(
        validate_hosting_remote_request(&bad, &context),
        Err(HostingRemoteValidationError::ServiceSubjectMismatch)
    );

    let mut bad = request.clone();
    bad.caller_subject = Subject::new([0x47; 16], [0x48; 16]);
    assert_eq!(
        validate_hosting_remote_request(&bad, &context),
        Err(HostingRemoteValidationError::OperatorUnauthorized)
    );

    let mut denied = context.clone();
    denied.expected_service_subject = None;
    assert_eq!(
        validate_hosting_remote_request(&request, &denied),
        Err(HostingRemoteValidationError::OperatorUnauthorized)
    );
}

#[test]
fn logical_member_request_requires_active_binding_generation_and_revision() {
    let request = member_request(HostingRemoteAction::MemberRetrieve);
    let context = member_context();
    assert_eq!(validate_hosting_remote_request(&request, &context), Ok(()));

    let mut inactive = context.clone();
    inactive.member_binding.as_mut().unwrap().active = false;
    assert_eq!(
        validate_hosting_remote_request(&request, &inactive),
        Err(HostingRemoteValidationError::MemberNotAuthorized)
    );

    let mut wrong_endpoint = context.clone();
    wrong_endpoint.member_binding.as_mut().unwrap().endpoint_id = [0x99; 32];
    assert_eq!(
        validate_hosting_remote_request(&request, &wrong_endpoint),
        Err(HostingRemoteValidationError::MemberNotAuthorized)
    );

    let mut wrong_group = context.clone();
    wrong_group.member_binding.as_mut().unwrap().group_id = [0x82; 16];
    assert_eq!(
        validate_hosting_remote_request(&request, &wrong_group),
        Err(HostingRemoteValidationError::MemberNotAuthorized)
    );

    let mut wrong_epoch = context.clone();
    wrong_epoch.member_binding.as_mut().unwrap().group_epoch = 3;
    assert_eq!(
        validate_hosting_remote_request(&request, &wrong_epoch),
        Err(HostingRemoteValidationError::MemberNotAuthorized)
    );

    let mut missing_object = member_request(HostingRemoteAction::MemberRetrieve);
    missing_object.target_object_id = None;
    assert!(matches!(
        validate_hosting_remote_request(&missing_object, &context),
        Err(HostingRemoteValidationError::InvalidRequest(_))
    ));

    let mut stale_generation = request.clone();
    stale_generation.instance_generation = 1;
    assert_eq!(
        validate_hosting_remote_request(&stale_generation, &context),
        Err(HostingRemoteValidationError::GenerationStale {
            expected: 2,
            actual: 1,
        })
    );
    assert_eq!(
        HostingRemoteValidationError::GenerationStale {
            expected: 2,
            actual: 1
        }
        .result_code(),
        "HOSTING_GENERATION_STALE"
    );

    let mut old_revision = request.clone();
    old_revision.expected_revision = Some(2);
    assert_eq!(
        validate_hosting_remote_request(&old_revision, &context),
        Err(HostingRemoteValidationError::RevisionConflict {
            expected: 2,
            actual: 3,
        })
    );
    assert_eq!(
        HostingRemoteValidationError::RevisionConflict {
            expected: 2,
            actual: 3
        }
        .result_code(),
        "HOSTING_VERSION_CONFLICT"
    );
}

#[test]
fn logical_deadline_writer_generation_and_takeover_proof_are_enforced() {
    let request = member_request(HostingRemoteAction::MemberRetrieve);
    let context = member_context();

    let mut expired = request.clone();
    expired.expires_at_ms = 1_000;
    assert_eq!(
        validate_hosting_remote_request(&expired, &context),
        Err(HostingRemoteValidationError::Expired)
    );
    assert_eq!(
        HostingRemoteValidationError::Expired.result_code(),
        "HOSTING_GRANT_EXPIRED"
    );

    let mut expired_deadline = request.clone();
    expired_deadline.deadline_ms = 1_000;
    assert_eq!(
        validate_hosting_remote_request(&expired_deadline, &context),
        Err(HostingRemoteValidationError::DeadlineInvalid)
    );

    let mut deadline_after_expiry = request.clone();
    deadline_after_expiry.deadline_ms = 2_001;
    assert_eq!(
        validate_hosting_remote_request(&deadline_after_expiry, &context),
        Err(HostingRemoteValidationError::DeadlineInvalid)
    );

    let mut old_writer = request.clone();
    old_writer.writer_generation = Some(1);
    assert_eq!(
        validate_hosting_remote_request(&old_writer, &context),
        Err(HostingRemoteValidationError::WriterGenerationConflict {
            expected: 2,
            actual: 1
        })
    );
    assert_eq!(
        HostingRemoteValidationError::WriterGenerationConflict {
            expected: 2,
            actual: 1
        }
        .result_code(),
        "HOSTING_LEASE_CONFLICT"
    );

    let mut takeover = platform_request();
    takeover.action = HostingRemoteAction::PlatformForceTakeover;
    takeover.target_assignment_id = Some([0x92; 16]);
    takeover.expected_revision = Some(1);
    let mut takeover_context = platform_context();
    takeover_context.target_revision = Some(1);
    assert_eq!(
        validate_hosting_remote_request(&takeover, &takeover_context),
        Err(HostingRemoteValidationError::TakeoverBlocked)
    );
    assert_eq!(
        HostingRemoteValidationError::TakeoverBlocked.result_code(),
        "HOSTING_TAKEOVER_BLOCKED"
    );
    takeover.old_writer_isolated = Some(true);
    assert_eq!(
        validate_hosting_remote_request(&takeover, &takeover_context),
        Err(HostingRemoteValidationError::ControlNotFrozen)
    );
    assert_eq!(
        HostingRemoteValidationError::ControlNotFrozen.result_code(),
        "HOSTING_PLATFORM_CONTROL_NOT_FROZEN"
    );

    let mut remote_write = platform_request();
    remote_write.action = HostingRemoteAction::PlatformRemoteWrite;
    remote_write.target_assignment_id = Some([0x92; 16]);
    remote_write.expected_revision = Some(1);
    remote_write.writer_generation = Some(2);
    let mut write_context = platform_context();
    write_context.target_revision = Some(1);
    write_context.target_writer_generation = Some(2);
    assert_eq!(
        validate_hosting_remote_request(&remote_write, &write_context),
        Err(HostingRemoteValidationError::ControlNotFrozen)
    );
}

#[test]
fn logical_response_unknown_is_never_success_and_requires_authoritative_query() {
    let unknown = HostingRemoteResponse::unknown([0x11; 16], "remote-op-1");
    assert_eq!(unknown.result, HostingRemoteResultClass::Unknown);
    assert_eq!(unknown.result_code, "HOSTING_RESULT_UNKNOWN");
    assert!(unknown.authoritative_query_required);
    assert!(!unknown.is_success());
    assert!(unknown.requires_authoritative_query());
    assert_eq!(validate_hosting_remote_response(&unknown), Ok(()));

    let mut dishonest_unknown = unknown.clone();
    dishonest_unknown.authoritative_query_required = false;
    assert!(matches!(
        validate_hosting_remote_response(&dishonest_unknown),
        Err(HostingRemoteValidationError::InvalidRequest(_))
    ));

    let mut missing_state = HostingRemoteResponse {
        protocol_version: HOSTING_REMOTE_LOGICAL_PROTOCOL_VERSION,
        request_id: [0x11; 16],
        operation_id: "remote-op-1".into(),
        result: HostingRemoteResultClass::Success,
        result_code: "HOSTING_REMOTE_OK".into(),
        revision: Some(2),
        state: None,
        authoritative_query_required: false,
        public_payload: None,
    };
    assert!(matches!(
        validate_hosting_remote_response(&missing_state),
        Err(HostingRemoteValidationError::InvalidRequest(_))
    ));
    missing_state.state = Some("PUBLISHED".into());
    assert_eq!(validate_hosting_remote_response(&missing_state), Ok(()));
    assert!(missing_state.is_success());

    let mut bad_version = missing_state.clone();
    bad_version.protocol_version = 9;
    assert_eq!(
        validate_hosting_remote_response(&bad_version),
        Err(HostingRemoteValidationError::UnsupportedVersion)
    );

    let rejected = HostingRemoteResponse::for_validation_error(
        &platform_request(),
        HostingRemoteValidationError::TenantMismatch,
    );
    assert_eq!(rejected.result, HostingRemoteResultClass::Rejected);
    assert_eq!(rejected.result_code, "HOSTING_TENANT_MISMATCH");
    assert!(!rejected.is_success());
    assert!(!rejected.requires_authoritative_query());
    assert_eq!(validate_hosting_remote_response(&rejected), Ok(()));

    let conflict = HostingRemoteResponse::for_validation_error(
        &platform_request(),
        HostingRemoteValidationError::RevisionConflict {
            expected: 1,
            actual: 2,
        },
    );
    assert_eq!(conflict.result, HostingRemoteResultClass::Conflict);
    assert_eq!(conflict.result_code, "HOSTING_VERSION_CONFLICT");
}
