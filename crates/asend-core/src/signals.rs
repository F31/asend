use std::fmt;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::platform::PlatformExit;
use asend_kernel::{LoadControl, LoadError};

#[derive(Debug)]
pub enum SignalError {
    Io(std::io::Error),
    Load(LoadError),
}

impl fmt::Display for SignalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "signal io error: {error}"),
            Self::Load(error) => write!(f, "shutdown load error: {error}"),
        }
    }
}

impl std::error::Error for SignalError {}

impl From<LoadError> for SignalError {
    fn from(value: LoadError) -> Self {
        Self::Load(value)
    }
}

pub struct ShutdownSignalWatcher {
    load: Arc<LoadControl>,
    timeout: Duration,
    #[cfg(unix)]
    interrupt: tokio::signal::unix::Signal,
    #[cfg(unix)]
    terminate: tokio::signal::unix::Signal,
}

impl ShutdownSignalWatcher {
    pub fn install(load: Arc<LoadControl>, timeout: Duration) -> std::io::Result<Self> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{signal, SignalKind};
            Ok(Self {
                load,
                timeout,
                interrupt: signal(SignalKind::interrupt())?,
                terminate: signal(SignalKind::terminate())?,
            })
        }
        #[cfg(not(unix))]
        {
            Ok(Self { load, timeout })
        }
    }

    pub async fn wait(self) -> Result<(), SignalError> {
        self.wait_with_exit().await.map(|_| ())
    }

    pub async fn wait_with_exit(self) -> Result<PlatformExit, SignalError> {
        #[cfg(unix)]
        let Self {
            load,
            timeout,
            mut interrupt,
            mut terminate,
        } = self;
        #[cfg(not(unix))]
        let Self { load, timeout } = self;
        #[cfg(unix)]
        let cause = tokio::select! {
            _ = interrupt.recv() => PlatformExit::Interrupt,
            _ = terminate.recv() => PlatformExit::Terminate,
            result = tokio::signal::ctrl_c() => {
                result.map_err(SignalError::Io)?;
                PlatformExit::CtrlC
            }
        };
        #[cfg(not(unix))]
        let cause = {
            tokio::signal::ctrl_c().await.map_err(SignalError::Io)?;
            PlatformExit::CtrlC
        };
        load.begin_shutdown_at(SystemTime::now(), timeout)
            .map_err(SignalError::Load)?;
        Ok(cause)
    }
}
