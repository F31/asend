#[cfg(unix)]
use std::sync::Arc;

use asend_core::platform::PlatformExit;
#[cfg(unix)]
use asend_core::platform::ShutdownHandle;
#[cfg(unix)]
use asend_kernel::{Lifecycle, LoadControl, LoadError};

#[test]
fn platform_exit_codes_are_conventional() {
    assert_eq!(PlatformExit::Normal.code(), 0);
    assert_eq!(PlatformExit::Interrupt.code(), 130);
    assert_eq!(PlatformExit::Terminate.code(), 143);
    assert_eq!(PlatformExit::CtrlC.code(), 130);
}

#[cfg(unix)]
#[test]
fn shutdown_handle_owns_os_handle_and_releases_on_drop() {
    use std::os::fd::OwnedFd;

    let load = Arc::new(LoadControl::new(4));
    let file = std::fs::File::open("/dev/null").unwrap();
    let fd: OwnedFd = file.into();
    let raw = {
        use std::os::fd::AsRawFd;
        fd.as_raw_fd()
    };
    let handle = ShutdownHandle::bind(load.clone(), fd).unwrap();
    assert_eq!(load.handles(), 1);
    assert_eq!(load.timers(), 0);
    #[cfg(unix)]
    assert_eq!(handle.raw_handle(), raw);
    drop(handle);
    assert_eq!(load.handles(), 0);

    load.begin_shutdown().unwrap();
    assert_eq!(load.lifecycle(), Lifecycle::Stopping);
    let file = std::fs::File::open("/dev/null").unwrap();
    let result = ShutdownHandle::bind(load.clone(), file.into());
    assert!(matches!(result, Err(LoadError::Busy)));
    assert_eq!(load.handles(), 0);
}
