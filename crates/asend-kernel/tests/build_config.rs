use std::time::Duration;

use asend_kernel::config::{
    BuildProfile, CapabilityProfile, Component, ConfigError, ConfigSource, RuntimeConfig,
    RuntimeKey, RuntimeOverrides, SecurityGuarantee, BUILD_PROFILES, CAPABILITY_FILE_SEND,
    CAPABILITY_FILE_TRANSFER, CAPABILITY_GROUP, CAPABILITY_MESSAGING, CAPABILITY_RUNTIME,
    DEFAULT_MAX_CONTROL,
};

#[test]
fn build_capability_matrix_declares_all_profiles_and_retains_security() {
    let names: Vec<&str> = BuildProfile::ALL.iter().map(|p| p.name()).collect();
    assert_eq!(
        names,
        vec![
            "minimal",
            "messaging",
            "transfer",
            "headless",
            "desktop",
            "mobile"
        ]
    );
    assert_eq!(BUILD_PROFILES.len(), BuildProfile::ALL.len());
    for profile in BuildProfile::ALL {
        assert_eq!(BuildProfile::parse(profile.name()), Some(profile));
        let definition = profile.definition();
        assert_eq!(definition.profile, profile);
        assert!(
            definition
                .security
                .contains(&SecurityGuarantee::BindingRevocation),
            "{profile:?} must retain binding/revocation checks"
        );
        assert!(
            definition
                .security
                .contains(&SecurityGuarantee::AtomicPersistence),
            "{profile:?} must retain atomic persistence semantics"
        );
        if definition.components.contains(&Component::NetworkTls) {
            assert!(
                definition
                    .security
                    .contains(&SecurityGuarantee::TlsIdentityVerification),
                "{profile:?} enables networking and must retain TLS identity verification"
            );
        }
        if definition.components.contains(&Component::Transfer) {
            assert!(definition.components.contains(&Component::Messaging));
            assert!(definition.components.contains(&Component::NetworkTls));
        }
        let summary = profile.summary_line();
        assert!(summary.contains(&format!("profile={}", profile.name())));
    }
    assert!(BuildProfile::parse("unknown").is_none());

    let minimal = BuildProfile::Minimal.definition();
    for forbidden in [
        Component::NetworkTls,
        Component::SqliteStorage,
        Component::Messaging,
        Component::Transfer,
        Component::DesktopHttp,
    ] {
        assert!(!minimal.components.contains(&forbidden));
    }
    let mobile = BuildProfile::Mobile.definition();
    assert!(mobile.components.contains(&Component::MobileSnapshot));
    assert!(mobile.components.contains(&Component::SqliteStorage));
    assert!(!mobile.components.contains(&Component::NetworkTls));
    assert!(!mobile.components.contains(&Component::Transfer));
    let desktop = BuildProfile::Desktop.definition();
    assert!(desktop.components.contains(&Component::DesktopHttp));
    assert!(desktop.components.contains(&Component::Transfer));
    assert!(desktop.components.contains(&Component::HeadlessDaemon));
}

#[test]
fn configuration_sources_validate_defaults_bounds_duplicates_and_security_immutability() {
    let defaults = RuntimeConfig::default();
    assert_eq!(defaults.concurrency, 8);
    assert_eq!(defaults.sample_interval, Duration::from_secs(1));
    assert_eq!(defaults.shutdown_timeout, Duration::from_secs(5));
    assert!(!defaults.extensions_enabled);
    assert!(!defaults.auto_public);
    assert!(!defaults.contribute_uploads);
    assert!(defaults.validate().is_ok());
    assert!(ConfigSource::Default.is_supported());
    assert!(ConfigSource::Cli.is_supported());
    assert!(!ConfigSource::Environment.is_supported());
    assert!(!ConfigSource::File.is_supported());

    let mut overrides = RuntimeOverrides::new();
    overrides
        .apply_cli_flag("--concurrency", "4")
        .expect("valid concurrency");
    overrides
        .set(RuntimeKey::SampleIntervalMs, "10", ConfigSource::Cli)
        .expect("valid sample");
    overrides
        .set(RuntimeKey::ShutdownTimeoutMs, "100", ConfigSource::Cli)
        .expect("valid shutdown");
    let resolved = overrides
        .resolve(defaults.clone())
        .expect("resolve overrides");
    assert_eq!(resolved.concurrency, 4);
    assert_eq!(resolved.sample_interval, Duration::from_millis(10));
    assert_eq!(resolved.shutdown_timeout, Duration::from_millis(100));
    assert!(!resolved.extensions_enabled);
    assert!(!resolved.auto_public);
    assert!(!resolved.contribute_uploads);

    let mut duplicate = RuntimeOverrides::new();
    duplicate
        .apply_cli_flag("--concurrency", "4")
        .expect("first value");
    assert_eq!(
        duplicate.apply_cli_flag("--concurrency", "5"),
        Err(ConfigError::DuplicateKey("concurrency"))
    );
    assert_eq!(
        duplicate.set(RuntimeKey::Concurrency, "5", ConfigSource::Environment),
        Err(ConfigError::UnsupportedSource(ConfigSource::Environment))
    );
    assert_eq!(
        duplicate.set(RuntimeKey::Concurrency, "5", ConfigSource::File),
        Err(ConfigError::UnsupportedSource(ConfigSource::File))
    );
    assert!(matches!(
        RuntimeOverrides::new().apply_cli_flag("--unknown", "1"),
        Err(ConfigError::UnknownKey(_))
    ));
    for (key, raw) in [
        (RuntimeKey::Concurrency, "0"),
        (RuntimeKey::Concurrency, "100001"),
        (RuntimeKey::Concurrency, "abc"),
        (RuntimeKey::Concurrency, ""),
        (RuntimeKey::SampleIntervalMs, "0"),
        (RuntimeKey::SampleIntervalMs, "-1"),
        (RuntimeKey::ShutdownTimeoutMs, "0"),
    ] {
        let mut overrides = RuntimeOverrides::new();
        assert!(
            matches!(
                overrides.set(key, raw, ConfigSource::Cli),
                Err(ConfigError::InvalidValue { .. })
            ),
            "key={key:?} raw={raw:?}"
        );
    }

    let invalid_default = RuntimeConfig {
        concurrency: 0,
        ..RuntimeConfig::default()
    };
    assert!(matches!(
        invalid_default.validate(),
        Err(ConfigError::InvalidValue { .. })
    ));
    let invalid_sample = RuntimeConfig {
        sample_interval: Duration::ZERO,
        ..RuntimeConfig::default()
    };
    assert!(invalid_sample.validate().is_err());
    let invalid_shutdown = RuntimeConfig {
        shutdown_timeout: Duration::ZERO,
        ..RuntimeConfig::default()
    };
    assert!(invalid_shutdown.validate().is_err());
    assert_eq!(
        RuntimeKey::from_cli_flag("--concurrency"),
        Some(RuntimeKey::Concurrency)
    );
    assert_eq!(RuntimeKey::Concurrency.cli_flag(), "--concurrency");
}

#[test]
fn business_capability_profiles_are_typed_and_bounded() {
    let profiles: [CapabilityProfile; 5] = [
        CAPABILITY_MESSAGING,
        CAPABILITY_GROUP,
        CAPABILITY_RUNTIME,
        CAPABILITY_FILE_SEND,
        CAPABILITY_FILE_TRANSFER,
    ];
    for profile in profiles {
        assert!(!profile.name.is_empty());
        assert_eq!(profile.max_control, DEFAULT_MAX_CONTROL);
        assert!(
            profile.enabled.contains(&"envelope") && profile.enabled.contains(&"durable_receipt"),
            "{} missing base capabilities",
            profile.name
        );
        for required in profile.required {
            assert!(profile.enabled.contains(required));
        }
    }
    assert!(CAPABILITY_FILE_SEND.required.contains(&"file_v1"));
    assert!(CAPABILITY_RUNTIME.enabled.contains(&"group_v1"));
    assert!(CAPABILITY_RUNTIME.enabled.contains(&"resource_ref_v1"));
    assert!(CAPABILITY_GROUP.enabled.contains(&"group_v1"));
    assert!(CAPABILITY_FILE_TRANSFER.enabled.contains(&"file_v1"));
    assert_eq!(DEFAULT_MAX_CONTROL, 65_536);
}
