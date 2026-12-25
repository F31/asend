use std::sync::Arc;

use asend_kernel::{LoadControl, LoadError};

#[cfg(unix)]
pub type OwnedOsHandle = std::os::fd::OwnedFd;
#[cfg(unix)]
pub type RawOsHandle = std::os::fd::RawFd;

#[cfg(windows)]
pub type OwnedOsHandle = std::os::windows::io::OwnedHandle;
#[cfg(windows)]
pub type RawOsHandle = std::os::windows::io::RawHandle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformExit {
    Normal,
    Interrupt,
    Terminate,
    CtrlC,
}

impl PlatformExit {
    pub fn code(self) -> i32 {
        match self {
            Self::Normal => 0,
            Self::Interrupt | Self::CtrlC => 130,
            Self::Terminate => 143,
        }
    }
}

pub struct ShutdownHandle {
    load: Arc<LoadControl>,
    handle: Option<OwnedOsHandle>,
}

impl ShutdownHandle {
    pub fn bind(load: Arc<LoadControl>, handle: OwnedOsHandle) -> Result<Self, LoadError> {
        load.acquire_handle()?;
        Ok(Self {
            load,
            handle: Some(handle),
        })
    }

    #[cfg(unix)]
    pub fn raw_handle(&self) -> RawOsHandle {
        use std::os::fd::AsRawFd;
        self.handle.as_ref().expect("handle present").as_raw_fd()
    }

    #[cfg(windows)]
    pub fn raw_handle(&self) -> RawOsHandle {
        use std::os::windows::io::AsRawHandle;
        self.handle
            .as_ref()
            .expect("handle present")
            .as_raw_handle()
    }
}

impl Drop for ShutdownHandle {
    fn drop(&mut self) {
        let _ = self.handle.take();
        let _ = self.load.release_handle();
    }
}
