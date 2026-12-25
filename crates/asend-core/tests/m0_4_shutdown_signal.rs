#[cfg(unix)]
use std::process::Command;
#[cfg(unix)]
use std::sync::Arc;
#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use asend_core::platform::PlatformExit;
#[cfg(unix)]
use asend_core::signals::ShutdownSignalWatcher;
#[cfg(unix)]
use asend_kernel::{Lifecycle, LoadControl};

#[cfg(unix)]
#[tokio::test]
async fn unix_shutdown_signal_watcher_triggers_stopping() {
    let load = Arc::new(LoadControl::new(4));
    let watcher = ShutdownSignalWatcher::install(load.clone(), Duration::from_secs(2)).unwrap();
    let task = tokio::spawn(async move { watcher.wait_with_exit().await });
    let status = Command::new("kill")
        .args(["-TERM", &std::process::id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    let result = tokio::time::timeout(Duration::from_secs(2), task)
        .await
        .unwrap()
        .unwrap();
    let cause = result.unwrap();
    assert_eq!(cause, PlatformExit::Terminate);
    assert_eq!(cause.code(), 143);
    assert_eq!(load.lifecycle(), Lifecycle::Stopping);
}
