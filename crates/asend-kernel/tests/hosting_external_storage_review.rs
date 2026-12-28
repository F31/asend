use asend_kernel::{
    evaluate_hosting_external_storage_candidate, HostingExternalStorageReview,
    HostingStorageAccessControl, HostingStorageCapabilities, HostingStorageDecisionDenial,
    HostingStoragePlaintextVisibility, HostingStorageRequirement,
    HostingStorageRevocationPropagation,
};

fn strict_external_capabilities() -> HostingStorageCapabilities {
    HostingStorageCapabilities {
        external_object_storage: true,
        access_control: HostingStorageAccessControl::PerRequestAuthorization,
        revocation_propagation: HostingStorageRevocationPropagation::Immediate,
        max_cache_ttl_ms: 0,
        region: "external-region-a".into(),
        plaintext_visibility: HostingStoragePlaintextVisibility::HostOnly,
    }
}

fn valid_review() -> HostingExternalStorageReview {
    HostingExternalStorageReview {
        adapter_label: "external-object-store-review".into(),
        dependency: "none-yet".into(),
        license: "NO_ASSET_SELECTED".into(),
        platforms: vec!["linux".into(), "windows".into()],
        binary_size_impact_bytes: 1,
    }
}

#[test]
fn nd39_external_storage_requires_review_and_is_disabled_by_default() {
    let capabilities = strict_external_capabilities();
    let review = valid_review();

    // Default off: even a capability-compliant external adapter and a complete
    // review are not selected until the deployment explicitly opts in.
    assert_eq!(
        evaluate_hosting_external_storage_candidate(
            &capabilities,
            HostingStorageRequirement::StrictRevocation,
            None,
            false
        ),
        Err(HostingStorageDecisionDenial::ExternalStorageDisabled)
    );
    assert_eq!(
        evaluate_hosting_external_storage_candidate(
            &capabilities,
            HostingStorageRequirement::StrictRevocation,
            Some(&review),
            false
        ),
        Err(HostingStorageDecisionDenial::ExternalStorageDisabled)
    );

    // Explicit opt-in without a complete review remains rejected.
    assert_eq!(
        evaluate_hosting_external_storage_candidate(
            &capabilities,
            HostingStorageRequirement::StrictRevocation,
            None,
            true
        ),
        Err(HostingStorageDecisionDenial::ExternalReviewUnproven)
    );
    let invalid_reviews = [
        HostingExternalStorageReview {
            adapter_label: "".into(),
            ..review.clone()
        },
        HostingExternalStorageReview {
            adapter_label: "bad\nlabel".into(),
            ..review.clone()
        },
        HostingExternalStorageReview {
            dependency: "  ".into(),
            ..review.clone()
        },
        HostingExternalStorageReview {
            license: "".into(),
            ..review.clone()
        },
        HostingExternalStorageReview {
            platforms: Vec::new(),
            ..review.clone()
        },
        HostingExternalStorageReview {
            platforms: vec!["linux".into(), "bad\nplatform".into()],
            ..review.clone()
        },
        HostingExternalStorageReview {
            binary_size_impact_bytes: 0,
            ..review.clone()
        },
    ];
    for invalid in invalid_reviews {
        assert_eq!(
            evaluate_hosting_external_storage_candidate(
                &capabilities,
                HostingStorageRequirement::StrictRevocation,
                Some(&invalid),
                true
            ),
            Err(HostingStorageDecisionDenial::ExternalReviewUnproven),
            "invalid review unexpectedly accepted: {invalid:?}"
        );
    }

    // Only explicit opt-in plus a complete dependency/license/platform/size
    // review and all strict-revocation hard conditions admits an external
    // candidate.
    assert_eq!(
        evaluate_hosting_external_storage_candidate(
            &capabilities,
            HostingStorageRequirement::StrictRevocation,
            Some(&review),
            true
        ),
        Ok(())
    );
    assert!(review.validate().is_ok());
    assert_eq!(
        HostingStorageDecisionDenial::ExternalStorageDisabled.as_reason_code(),
        "HOSTING_EXTERNAL_STORAGE_DISABLED"
    );
    assert_eq!(
        HostingStorageDecisionDenial::ExternalReviewUnproven.as_reason_code(),
        "HOSTING_STORAGE_REVIEW_UNPROVEN"
    );
}

#[test]
fn nd39_local_store_remains_admitted_without_external_review_or_opt_in() {
    let local = HostingStorageCapabilities {
        external_object_storage: false,
        access_control: HostingStorageAccessControl::PerRequestAuthorization,
        revocation_propagation: HostingStorageRevocationPropagation::Immediate,
        max_cache_ttl_ms: 0,
        region: "local-controlled".into(),
        plaintext_visibility: HostingStoragePlaintextVisibility::HostOnly,
    };
    assert_eq!(
        evaluate_hosting_external_storage_candidate(
            &local,
            HostingStorageRequirement::StrictRevocation,
            None,
            false
        ),
        Ok(())
    );

    // Strict revocation remains checked before any opt-in/review gate.
    let without_strict_revocation = HostingStorageCapabilities {
        revocation_propagation: HostingStorageRevocationPropagation::None,
        ..strict_external_capabilities()
    };
    assert_eq!(
        evaluate_hosting_external_storage_candidate(
            &without_strict_revocation,
            HostingStorageRequirement::StrictRevocation,
            None,
            false
        ),
        Err(HostingStorageDecisionDenial::RevocationUnproven)
    );
}
