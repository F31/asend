use asend_kernel::{
    evaluate_hosting_storage_candidate, select_hosting_storage_candidate,
    HostingStorageAccessControl, HostingStorageCandidate, HostingStorageCapabilities,
    HostingStorageDecisionDenial, HostingStoragePlaintextVisibility, HostingStorageRequirement,
    HostingStorageRevocationPropagation,
};

fn local_capabilities() -> HostingStorageCapabilities {
    HostingStorageCapabilities {
        external_object_storage: false,
        access_control: HostingStorageAccessControl::PerRequestAuthorization,
        revocation_propagation: HostingStorageRevocationPropagation::Immediate,
        max_cache_ttl_ms: 0,
        region: "local-controlled".into(),
        plaintext_visibility: HostingStoragePlaintextVisibility::HostOnly,
    }
}

fn external_without_strict_revocation() -> HostingStorageCapabilities {
    HostingStorageCapabilities {
        external_object_storage: true,
        access_control: HostingStorageAccessControl::PerRequestAuthorization,
        revocation_propagation: HostingStorageRevocationPropagation::None,
        max_cache_ttl_ms: 0,
        region: "provider-region".into(),
        plaintext_visibility: HostingStoragePlaintextVisibility::HostOnly,
    }
}

#[test]
fn nd39_strict_revocation_requires_all_declared_hard_conditions() {
    let good = local_capabilities();
    assert_eq!(
        evaluate_hosting_storage_candidate(&good, HostingStorageRequirement::StrictRevocation),
        Ok(())
    );
    assert_eq!(
        evaluate_hosting_storage_candidate(
            &HostingStorageCapabilities {
                access_control: HostingStorageAccessControl::OpaqueCapabilityUrl,
                ..good.clone()
            },
            HostingStorageRequirement::StrictRevocation
        ),
        Err(HostingStorageDecisionDenial::AccessControlUnproven)
    );
    assert_eq!(
        evaluate_hosting_storage_candidate(
            &HostingStorageCapabilities {
                access_control: HostingStorageAccessControl::Public,
                ..good.clone()
            },
            HostingStorageRequirement::StrictRevocation
        ),
        Err(HostingStorageDecisionDenial::AccessControlUnproven)
    );
    for propagation in [
        HostingStorageRevocationPropagation::Bounded,
        HostingStorageRevocationPropagation::None,
    ] {
        assert_eq!(
            evaluate_hosting_storage_candidate(
                &HostingStorageCapabilities {
                    revocation_propagation: propagation,
                    ..good.clone()
                },
                HostingStorageRequirement::StrictRevocation
            ),
            Err(HostingStorageDecisionDenial::RevocationUnproven)
        );
    }
    assert_eq!(
        evaluate_hosting_storage_candidate(
            &HostingStorageCapabilities {
                max_cache_ttl_ms: 1,
                ..good.clone()
            },
            HostingStorageRequirement::StrictRevocation
        ),
        Err(HostingStorageDecisionDenial::CacheTtlUnbounded)
    );
    for region in ["", "  ", "bad\nregion"] {
        assert_eq!(
            evaluate_hosting_storage_candidate(
                &HostingStorageCapabilities {
                    region: region.into(),
                    ..good.clone()
                },
                HostingStorageRequirement::StrictRevocation
            ),
            Err(HostingStorageDecisionDenial::RegionUnspecified)
        );
    }
    for visibility in [
        HostingStoragePlaintextVisibility::ProviderVisible,
        HostingStoragePlaintextVisibility::Public,
    ] {
        assert_eq!(
            evaluate_hosting_storage_candidate(
                &HostingStorageCapabilities {
                    plaintext_visibility: visibility,
                    ..good.clone()
                },
                HostingStorageRequirement::StrictRevocation
            ),
            Err(HostingStorageDecisionDenial::PlaintextExposed)
        );
    }
    assert_eq!(
        HostingStorageDecisionDenial::RevocationUnproven.as_reason_code(),
        "HOSTING_STORAGE_REVOCATION_UNPROVEN"
    );
}

#[test]
fn nd39_external_storage_without_strict_revocation_is_rejected_not_selected_or_expanded() {
    let external = HostingStorageCandidate {
        adapter_label: "external-cdn".into(),
        capabilities: external_without_strict_revocation(),
    };
    let local = HostingStorageCandidate {
        adapter_label: "local-controlled".into(),
        capabilities: local_capabilities(),
    };

    let with_fallback = select_hosting_storage_candidate(
        &[external.clone(), local.clone()],
        HostingStorageRequirement::StrictRevocation,
    );
    assert_eq!(with_fallback.selected.as_deref(), Some("local-controlled"));
    assert_eq!(with_fallback.candidates.len(), 2);
    assert!(!with_fallback.candidates[0].eligible);
    assert_eq!(
        with_fallback.candidates[0].denial,
        Some(HostingStorageDecisionDenial::RevocationUnproven)
    );
    assert!(with_fallback.candidates[1].eligible);
    assert!(with_fallback.candidates[1].denial.is_none());

    // Without an eligible candidate there is no selection and no automatic
    // fallback or expansion to the external store.
    let only_external =
        select_hosting_storage_candidate(&[external], HostingStorageRequirement::StrictRevocation);
    assert_eq!(only_external.selected, None);
    assert_eq!(only_external.candidates.len(), 1);
    assert!(!only_external.candidates[0].eligible);
    assert_eq!(
        only_external.candidates[0].denial,
        Some(HostingStorageDecisionDenial::RevocationUnproven)
    );

    let invalid_label = select_hosting_storage_candidate(
        &[HostingStorageCandidate {
            adapter_label: "bad\nlabel".into(),
            capabilities: local.capabilities.clone(),
        }],
        HostingStorageRequirement::StrictRevocation,
    );
    assert_eq!(invalid_label.selected, None);
    assert_eq!(
        invalid_label.candidates[0].denial,
        Some(HostingStorageDecisionDenial::InvalidCapabilities)
    );

    let none = select_hosting_storage_candidate(&[], HostingStorageRequirement::StrictRevocation);
    assert_eq!(none.selected, None);
    assert!(none.candidates.is_empty());
}
