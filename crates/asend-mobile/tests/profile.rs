use asend_kernel::config::BuildProfile;
use asend_mobile::{capability_summary, BUILD_PROFILE};

#[test]
fn mobile_entry_reports_mobile_profile_and_security() {
    assert_eq!(BUILD_PROFILE, BuildProfile::Mobile);
    let summary = capability_summary();
    assert!(summary.contains("profile=mobile"), "summary={summary:?}");
    assert!(summary.contains("mobile_snapshot"), "summary={summary:?}");
    assert!(
        summary.contains("binding_revocation"),
        "summary={summary:?}"
    );
    assert!(
        summary.contains("atomic_persistence"),
        "summary={summary:?}"
    );
}
