use std::time::{Duration, SystemTime};

use super::{
    valid_subject, AppError, AppResult, AppService, CallerContext, TargetSelector, TrustPolicy,
};
use asend_kernel::config::{DEFAULT_PAIRING_CONFIRM_TTL, DEFAULT_PAIRING_WINDOW};
use asend_kernel::{BindingEntry, BindingSnapshot, BindingState, PairingError, PairingSession};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BindingCounts {
    pub trusted: usize,
    pub revoked: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidatedTarget {
    pub subject: asend_kernel::Subject,
    pub endpoint_id: [u8; 32],
    pub binding_state: Option<BindingState>,
}

impl AppService {
    pub fn binding_snapshot(&self) -> AppResult<BindingSnapshot> {
        self.bindings
            .load()
            .map_err(|error| AppError::from_persist(error, "CORRUPT_BINDINGS", "bindings"))
    }

    pub fn save_bindings(&self, snapshot: &mut BindingSnapshot) -> AppResult<()> {
        snapshot.revision = self
            .bindings
            .save(snapshot.revision, &snapshot.store)
            .map_err(|error| AppError::from_persist(error, "CORRUPT_BINDINGS", "bindings"))?;
        Ok(())
    }

    pub fn binding_counts(&self, now: SystemTime) -> AppResult<BindingCounts> {
        let snapshot = self.binding_snapshot()?;
        Ok(BindingCounts {
            trusted: snapshot.store.live_len(now),
            revoked: snapshot.store.revoked().len(),
        })
    }

    pub fn binding_view(
        &self,
        now: SystemTime,
    ) -> AppResult<(BindingSnapshot, Vec<BindingEntry>, BindingCounts)> {
        let snapshot = self.binding_snapshot()?;
        let entries = snapshot.store.entries(now);
        let counts = BindingCounts {
            trusted: entries.iter().filter(|entry| !entry.expired).count(),
            revoked: snapshot.store.revoked().len(),
        };
        Ok((snapshot, entries, counts))
    }

    pub fn resolve_target(
        &self,
        caller: &CallerContext,
        selector: TargetSelector,
        policy: TrustPolicy,
        now: SystemTime,
    ) -> AppResult<ValidatedTarget> {
        let snapshot = self.binding_snapshot()?;
        resolve_target_in_store(caller, &snapshot.store, selector, policy, now)
    }

    pub fn prepare_target_binding(
        &self,
        caller: &CallerContext,
        selector: TargetSelector,
        policy: TrustPolicy,
        now: SystemTime,
    ) -> AppResult<(BindingSnapshot, ValidatedTarget)> {
        let mut snapshot = self.binding_snapshot()?;
        let target = resolve_target_in_store(caller, &snapshot.store, selector, policy, now)?;
        if policy == TrustPolicy::RegisterPending {
            snapshot
                .store
                .register_pending(
                    target.subject.domain_id,
                    target.subject.peer_id,
                    target.endpoint_id,
                    now,
                    now + DEFAULT_PAIRING_WINDOW,
                )
                .map_err(binding_error)?;
        }
        Ok((snapshot, target))
    }

    pub fn activate_target_binding(
        &self,
        snapshot: &mut BindingSnapshot,
        target: &ValidatedTarget,
        now: SystemTime,
    ) -> AppResult<()> {
        snapshot
            .store
            .activate_after_agree(target.endpoint_id, now, true)
            .map_err(binding_error)?;
        self.save_bindings(snapshot)
    }

    pub fn trust_device_active(
        &self,
        domain_id: [u8; 16],
        peer_id: [u8; 16],
        endpoint_id: [u8; 32],
        now: SystemTime,
        ttl: Duration,
    ) -> AppResult<BindingSnapshot> {
        let mut snapshot = self.binding_snapshot()?;
        snapshot
            .store
            .register_pending(domain_id, peer_id, endpoint_id, now, now + ttl)
            .and_then(|_| snapshot.store.activate_after_agree(endpoint_id, now, true))
            .map_err(|error| AppError::invalid("INVALID_RUNTIME", error.to_string()))?;
        self.save_bindings(&mut snapshot)?;
        Ok(snapshot)
    }

    pub fn provision_bindings(
        &self,
        trusted: &[([u8; 16], [u8; 16], [u8; 32])],
        revoked: &[[u8; 32]],
        now: SystemTime,
        ttl: Duration,
    ) -> AppResult<BindingSnapshot> {
        let mut snapshot = self.binding_snapshot()?;
        for (domain, peer, endpoint) in trusted {
            snapshot
                .store
                .register_pending(*domain, *peer, *endpoint, now, now + ttl)
                .and_then(|_| snapshot.store.activate_after_agree(*endpoint, now, true))
                .map_err(binding_error)?;
        }
        for endpoint in revoked {
            snapshot.store.revoke(*endpoint);
        }
        if !trusted.is_empty() || !revoked.is_empty() {
            self.save_bindings(&mut snapshot)?;
        }
        Ok(snapshot)
    }

    pub fn revoke_device(&self, endpoint: [u8; 32]) -> AppResult<BindingSnapshot> {
        self.bindings
            .revoke(endpoint)
            .map_err(|error| AppError::from_persist(error, "CORRUPT_BINDINGS", "bindings"))
    }

    pub fn confirm_pairing(
        &self,
        session: &PairingSession,
        now: SystemTime,
    ) -> AppResult<[u8; 32]> {
        let mut snapshot = self.binding_snapshot()?;
        session
            .register_pending_if_confirmed(
                &mut snapshot.store,
                now,
                now + DEFAULT_PAIRING_CONFIRM_TTL,
            )
            .map_err(|error| AppError::conflict("PAIRING_FAILED", error.to_string()))?;
        let remote = session
            .remote_endpoint_id()
            .ok_or_else(|| AppError::conflict("PAIRING_FAILED", "remote endpoint missing"))?;
        self.save_bindings(&mut snapshot)?;
        Ok(remote)
    }
}

fn binding_error(error: PairingError) -> AppError {
    match error {
        PairingError::Revoked => AppError::forbidden("REVOKED", error.to_string()),
        PairingError::Expired | PairingError::BindingExpiredOrMissing => {
            AppError::not_found("TARGET_NOT_FOUND", error.to_string())
        }
        _ => AppError::forbidden("NOT_TRUSTED", error.to_string()),
    }
}

fn resolve_target_in_store(
    caller: &CallerContext,
    store: &asend_kernel::BindingStore,
    selector: TargetSelector,
    policy: TrustPolicy,
    now: SystemTime,
) -> AppResult<ValidatedTarget> {
    if !valid_subject(caller.subject) || caller.endpoint_id.iter().all(|byte| *byte == 0) {
        return Err(AppError::invalid(
            "INVALID_CALLER",
            "caller context is incomplete",
        ));
    }
    let (subject, endpoint_id) = match selector {
        TargetSelector::Explicit {
            domain,
            peer,
            endpoint,
        } => {
            let subject = asend_kernel::Subject::new(domain, peer);
            if !valid_subject(subject) || endpoint.iter().all(|byte| *byte == 0) {
                return Err(AppError::invalid(
                    "INVALID_TARGET",
                    "target subject and endpoint must be non-zero",
                ));
            }
            if subject == caller.subject {
                return Err(AppError::invalid(
                    "INVALID_TARGET",
                    "local and target subject must differ",
                ));
            }
            match policy {
                TrustPolicy::RequireActive => {
                    match store.validate_business_identity(domain, peer, endpoint, now) {
                        Ok(BindingState::Active) => {}
                        _ => {
                            return Err(AppError::forbidden(
                                "NOT_TRUSTED",
                                "target endpoint is not an active binding",
                            ))
                        }
                    }
                }
                TrustPolicy::RegisterPending => {
                    if store.revoked().contains(&endpoint) {
                        return Err(AppError::forbidden(
                            "REVOKED",
                            "endpoint certificate revoked",
                        ));
                    }
                    let mut probe = store.clone();
                    probe
                        .register_pending(domain, peer, endpoint, now, now + DEFAULT_PAIRING_WINDOW)
                        .map_err(binding_error)?;
                }
            }
            (subject, endpoint)
        }
        TargetSelector::Saved { domain, peer } => {
            let subject = asend_kernel::Subject::new(domain, peer);
            if !valid_subject(subject) {
                return Err(AppError::invalid(
                    "INVALID_TARGET",
                    "target subject must be non-zero",
                ));
            }
            let entries: Vec<BindingEntry> = store
                .entries(now)
                .into_iter()
                .filter(|entry| entry.domain_id == domain && entry.peer_id == peer)
                .filter(|entry| !entry.expired)
                .filter(|entry| match policy {
                    TrustPolicy::RequireActive => entry.state == BindingState::Active,
                    TrustPolicy::RegisterPending => true,
                })
                .collect();
            match entries.as_slice() {
                [] => {
                    return Err(AppError::not_found(
                        "TARGET_NOT_FOUND",
                        "no saved trusted binding for peer; pass --trust DOMAIN:PEER:ENDPOINT",
                    ))
                }
                [entry] => (subject, entry.endpoint_id),
                _ => return Err(AppError::conflict(
                    "TARGET_AMBIGUOUS",
                    "multiple saved endpoints for peer; pass explicit --trust DOMAIN:PEER:ENDPOINT",
                )),
            }
        }
        TargetSelector::UniqueSaved => {
            let entries: Vec<BindingEntry> = store
                .entries(now)
                .into_iter()
                .filter(|entry| !entry.expired)
                .filter(|entry| match policy {
                    TrustPolicy::RequireActive => entry.state == BindingState::Active,
                    TrustPolicy::RegisterPending => true,
                })
                .collect();
            match entries.as_slice() {
                [] => {
                    return Err(AppError::not_found(
                        "TARGET_NOT_FOUND",
                        "no saved trusted binding; pass --trust DOMAIN:PEER:ENDPOINT",
                    ))
                }
                [entry] => (
                    asend_kernel::Subject::new(entry.domain_id, entry.peer_id),
                    entry.endpoint_id,
                ),
                _ => {
                    return Err(AppError::conflict(
                        "TARGET_AMBIGUOUS",
                        "multiple saved trusted bindings; pass --trust DOMAIN:PEER[:ENDPOINT]",
                    ))
                }
            }
        }
    };
    if subject == caller.subject {
        return Err(AppError::invalid(
            "INVALID_TARGET",
            "local and target subject must differ",
        ));
    }
    let binding_state = store.state(endpoint_id, now);
    Ok(ValidatedTarget {
        subject,
        endpoint_id,
        binding_state,
    })
}
