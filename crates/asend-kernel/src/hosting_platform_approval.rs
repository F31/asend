//! Transport-neutral independent approval model for future platform remote
//! control actions (HOST-46).
//!
//! This module only validates approval records and scope. It performs no I/O,
//! persistence, wire encoding or execution; the remote control contract remains
//! `NOT_FROZEN` and callers must continue refusing execution.

use crate::domain::Subject;
use crate::hosting_remote::HostingRemoteAction;

const MAX_OPERATION_ID_LEN: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingPlatformControlApproval {
    pub approval_id: [u8; 16],
    pub tenant_id: [u8; 16],
    pub operation_id: String,
    pub action: HostingRemoteAction,
    pub assignment_id: [u8; 16],
    pub lease_id: [u8; 16],
    pub requested_by: Subject,
    pub approved_by: Subject,
    pub requested_at_ms: u64,
    pub approved_at_ms: u64,
    pub expires_at_ms: u64,
    pub expected_revision: u64,
    pub writer_generation: u64,
    pub old_writer_isolated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostingPlatformControlApprovalContext {
    pub now_ms: u64,
    pub tenant_id: [u8; 16],
    pub operation_id: String,
    pub action: HostingRemoteAction,
    pub assignment_id: [u8; 16],
    pub lease_id: [u8; 16],
    pub requester: Subject,
    pub expected_revision: u64,
    pub writer_generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostingPlatformControlApprovalError {
    ApprovalRequired,
    InvalidApproval,
    SelfApproval,
    ScopeMismatch,
    Expired,
    TimeInvalid,
    TakeoverBlocked,
}

impl HostingPlatformControlApprovalError {
    pub const fn as_reason_code(self) -> &'static str {
        match self {
            Self::ApprovalRequired => "HOSTING_PLATFORM_CONTROL_APPROVAL_REQUIRED",
            Self::InvalidApproval => "HOSTING_PLATFORM_CONTROL_APPROVAL_INVALID",
            Self::SelfApproval => "HOSTING_PLATFORM_CONTROL_APPROVAL_SELF_APPROVAL",
            Self::ScopeMismatch => "HOSTING_PLATFORM_CONTROL_APPROVAL_SCOPE_MISMATCH",
            Self::Expired => "HOSTING_PLATFORM_CONTROL_APPROVAL_EXPIRED",
            Self::TimeInvalid => "HOSTING_PLATFORM_CONTROL_APPROVAL_TIME_INVALID",
            Self::TakeoverBlocked => "HOSTING_TAKEOVER_BLOCKED",
        }
    }

    pub const fn audit_result_code(self) -> &'static str {
        match self {
            Self::ApprovalRequired => "PLATFORM_CONTROL_APPROVAL_REQUIRED",
            Self::InvalidApproval => "PLATFORM_CONTROL_APPROVAL_INVALID",
            Self::SelfApproval => "PLATFORM_CONTROL_APPROVAL_SELF",
            Self::ScopeMismatch => "PLATFORM_CONTROL_APPROVAL_SCOPE_MISMATCH",
            Self::Expired => "PLATFORM_CONTROL_APPROVAL_EXPIRED",
            Self::TimeInvalid => "PLATFORM_CONTROL_APPROVAL_TIME_INVALID",
            Self::TakeoverBlocked => "PLATFORM_CONTROL_TAKEOVER_BLOCKED",
        }
    }
}

/// Pure default-deny validation of an independent platform control approval.
/// A valid approval is only a precondition: callers must still keep execution
/// disabled until the remote control contract is independently frozen.
pub fn validate_hosting_platform_control_approval(
    approval: Option<&HostingPlatformControlApproval>,
    context: &HostingPlatformControlApprovalContext,
) -> Result<(), HostingPlatformControlApprovalError> {
    let approval = approval.ok_or(HostingPlatformControlApprovalError::ApprovalRequired)?;
    if !nonzero16(approval.approval_id)
        || !nonzero16(approval.tenant_id)
        || !valid_operation_id(&approval.operation_id)
        || !approval.action.is_platform_control()
        || approval.expected_revision == 0
        || approval.writer_generation == 0
        || !approval.requested_by.valid()
        || !approval.approved_by.valid()
        || !nonzero16(context.tenant_id)
        || !valid_operation_id(&context.operation_id)
        || !context.action.is_platform_control()
        || !nonzero16(context.assignment_id)
        || !nonzero16(context.lease_id)
        || !context.requester.valid()
        || context.expected_revision == 0
        || context.writer_generation == 0
    {
        return Err(HostingPlatformControlApprovalError::InvalidApproval);
    }
    if approval.tenant_id != context.tenant_id
        || approval.operation_id != context.operation_id
        || approval.action != context.action
        || approval.assignment_id != context.assignment_id
        || approval.lease_id != context.lease_id
        || approval.requested_by != context.requester
        || approval.expected_revision != context.expected_revision
        || approval.writer_generation != context.writer_generation
    {
        return Err(HostingPlatformControlApprovalError::ScopeMismatch);
    }
    if approval.approved_by == approval.requested_by || approval.approved_by == context.requester {
        return Err(HostingPlatformControlApprovalError::SelfApproval);
    }
    if approval.requested_at_ms == 0
        || approval.approved_at_ms < approval.requested_at_ms
        || approval.expires_at_ms <= approval.approved_at_ms
        || context.now_ms < approval.approved_at_ms
    {
        return Err(HostingPlatformControlApprovalError::TimeInvalid);
    }
    if approval.expires_at_ms <= context.now_ms {
        return Err(HostingPlatformControlApprovalError::Expired);
    }
    if !approval.old_writer_isolated {
        return Err(HostingPlatformControlApprovalError::TakeoverBlocked);
    }
    Ok(())
}

fn nonzero16(value: [u8; 16]) -> bool {
    value.iter().any(|byte| *byte != 0)
}

fn valid_operation_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_OPERATION_ID_LEN && !value.chars().any(char::is_control)
}
