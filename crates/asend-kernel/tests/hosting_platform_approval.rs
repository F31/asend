use asend_kernel::{
    validate_hosting_platform_control_approval, HostingPlatformControlApproval,
    HostingPlatformControlApprovalContext, HostingPlatformControlApprovalError,
    HostingRemoteAction, HostingRemoteResponse, Subject,
};

fn requester() -> Subject {
    Subject::new([0x51; 16], [0x52; 16])
}

fn approver() -> Subject {
    Subject::new([0x71; 16], [0x72; 16])
}

fn valid_approval() -> HostingPlatformControlApproval {
    HostingPlatformControlApproval {
        approval_id: [0x81; 16],
        tenant_id: [0xa1; 16],
        operation_id: "platform-control-1".into(),
        action: HostingRemoteAction::PlatformForceTakeover,
        assignment_id: [0xb1; 16],
        lease_id: [0xb2; 16],
        requested_by: requester(),
        approved_by: approver(),
        requested_at_ms: 1_000,
        approved_at_ms: 1_100,
        expires_at_ms: 5_000,
        expected_revision: 3,
        writer_generation: 2,
        old_writer_isolated: true,
    }
}

fn valid_context() -> HostingPlatformControlApprovalContext {
    HostingPlatformControlApprovalContext {
        now_ms: 1_500,
        tenant_id: [0xa1; 16],
        operation_id: "platform-control-1".into(),
        action: HostingRemoteAction::PlatformForceTakeover,
        assignment_id: [0xb1; 16],
        lease_id: [0xb2; 16],
        requester: requester(),
        expected_revision: 3,
        writer_generation: 2,
    }
}

#[test]
fn platform_control_approval_requires_independent_scope_time_and_isolation() {
    let approval = valid_approval();
    let context = valid_context();
    assert_eq!(
        validate_hosting_platform_control_approval(Some(&approval), &context),
        Ok(())
    );
    assert_eq!(
        validate_hosting_platform_control_approval(None, &context),
        Err(HostingPlatformControlApprovalError::ApprovalRequired)
    );

    for invalid in [
        HostingPlatformControlApproval {
            approval_id: [0; 16],
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            tenant_id: [0; 16],
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            operation_id: "".into(),
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            operation_id: "bad\noperation".into(),
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            action: HostingRemoteAction::PlatformStatusRead,
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            expected_revision: 0,
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            writer_generation: 0,
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            requested_by: Subject::new([0; 16], [0; 16]),
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            approved_by: Subject::new([0; 16], [0; 16]),
            ..approval.clone()
        },
    ] {
        assert_eq!(
            validate_hosting_platform_control_approval(Some(&invalid), &context),
            Err(HostingPlatformControlApprovalError::InvalidApproval),
            "invalid approval unexpectedly accepted: {invalid:?}"
        );
    }

    for self_approved in [
        HostingPlatformControlApproval {
            approved_by: requester(),
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            requested_by: approver(),
            approved_by: approver(),
            ..approval.clone()
        },
    ] {
        let mut self_context = context.clone();
        self_context.requester = self_approved.requested_by;
        assert_eq!(
            validate_hosting_platform_control_approval(Some(&self_approved), &self_context),
            Err(HostingPlatformControlApprovalError::SelfApproval)
        );
    }
    let mut other_requester_context = context.clone();
    other_requester_context.requester = approver();
    assert_eq!(
        validate_hosting_platform_control_approval(Some(&approval), &other_requester_context),
        Err(HostingPlatformControlApprovalError::ScopeMismatch)
    );

    for scoped in [
        HostingPlatformControlApproval {
            tenant_id: [0xee; 16],
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            operation_id: "other-operation".into(),
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            action: HostingRemoteAction::PlatformLeaseRecovery,
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            assignment_id: [0xee; 16],
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            lease_id: [0xee; 16],
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            expected_revision: 4,
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            writer_generation: 3,
            ..approval.clone()
        },
    ] {
        assert_eq!(
            validate_hosting_platform_control_approval(Some(&scoped), &context),
            Err(HostingPlatformControlApprovalError::ScopeMismatch),
            "scope-mismatched approval unexpectedly accepted: {scoped:?}"
        );
    }

    for invalid_time in [
        HostingPlatformControlApproval {
            approved_at_ms: 900,
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            expires_at_ms: 1_100,
            ..approval.clone()
        },
        HostingPlatformControlApproval {
            requested_at_ms: 0,
            ..approval.clone()
        },
    ] {
        assert_eq!(
            validate_hosting_platform_control_approval(Some(&invalid_time), &context),
            Err(HostingPlatformControlApprovalError::TimeInvalid)
        );
    }
    let mut before_approval = context.clone();
    before_approval.now_ms = 1_050;
    assert_eq!(
        validate_hosting_platform_control_approval(Some(&approval), &before_approval),
        Err(HostingPlatformControlApprovalError::TimeInvalid)
    );
    let mut expired_context = context.clone();
    expired_context.now_ms = 5_000;
    assert_eq!(
        validate_hosting_platform_control_approval(Some(&approval), &expired_context),
        Err(HostingPlatformControlApprovalError::Expired)
    );

    let not_isolated = HostingPlatformControlApproval {
        old_writer_isolated: false,
        ..approval.clone()
    };
    assert_eq!(
        validate_hosting_platform_control_approval(Some(&not_isolated), &context),
        Err(HostingPlatformControlApprovalError::TakeoverBlocked)
    );

    for (error, reason, audit) in [
        (
            HostingPlatformControlApprovalError::ApprovalRequired,
            "HOSTING_PLATFORM_CONTROL_APPROVAL_REQUIRED",
            "PLATFORM_CONTROL_APPROVAL_REQUIRED",
        ),
        (
            HostingPlatformControlApprovalError::InvalidApproval,
            "HOSTING_PLATFORM_CONTROL_APPROVAL_INVALID",
            "PLATFORM_CONTROL_APPROVAL_INVALID",
        ),
        (
            HostingPlatformControlApprovalError::SelfApproval,
            "HOSTING_PLATFORM_CONTROL_APPROVAL_SELF_APPROVAL",
            "PLATFORM_CONTROL_APPROVAL_SELF",
        ),
        (
            HostingPlatformControlApprovalError::ScopeMismatch,
            "HOSTING_PLATFORM_CONTROL_APPROVAL_SCOPE_MISMATCH",
            "PLATFORM_CONTROL_APPROVAL_SCOPE_MISMATCH",
        ),
        (
            HostingPlatformControlApprovalError::Expired,
            "HOSTING_PLATFORM_CONTROL_APPROVAL_EXPIRED",
            "PLATFORM_CONTROL_APPROVAL_EXPIRED",
        ),
        (
            HostingPlatformControlApprovalError::TimeInvalid,
            "HOSTING_PLATFORM_CONTROL_APPROVAL_TIME_INVALID",
            "PLATFORM_CONTROL_APPROVAL_TIME_INVALID",
        ),
        (
            HostingPlatformControlApprovalError::TakeoverBlocked,
            "HOSTING_TAKEOVER_BLOCKED",
            "PLATFORM_CONTROL_TAKEOVER_BLOCKED",
        ),
    ] {
        assert_eq!(error.as_reason_code(), reason);
        assert_eq!(error.audit_result_code(), audit);
    }
}

#[test]
fn platform_control_approval_covers_all_actions_without_implying_success() {
    let base = valid_approval();
    let mut context = valid_context();
    for action in [
        HostingRemoteAction::PlatformLeaseRecovery,
        HostingRemoteAction::PlatformForceTakeover,
        HostingRemoteAction::PlatformRemoteWrite,
    ] {
        let approval = HostingPlatformControlApproval {
            action,
            ..base.clone()
        };
        context.action = action;
        assert_eq!(
            validate_hosting_platform_control_approval(Some(&approval), &context),
            Ok(())
        );
    }

    // Approval is a local precondition only; an unknown remote outcome still
    // requires an authoritative query and can never be treated as success.
    let unknown = HostingRemoteResponse::unknown([0x91; 16], "platform-control-unknown");
    assert!(!unknown.is_success());
    assert!(unknown.requires_authoritative_query());
}
