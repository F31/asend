use std::fmt;
use std::path::{Path, PathBuf};

use std::sync::Arc;

use asend_core::app::{AppService, UnavailableHostingRepository, OPERATIONS_FILE};
use asend_core::binding_repository::JsonBindingRepository;
use asend_core::data_dir::DataDir;
use asend_core::operations::OperationRepository;
use asend_kernel::config::{BuildProfile, MESSAGES_DB_FILE};
use asend_kernel::{NodeSnapshot, SystemClock};
use asend_store_sqlite::SqliteMessageStoreFactory;

pub const BUILD_PROFILE: BuildProfile = BuildProfile::Mobile;

pub fn capability_summary() -> String {
    BUILD_PROFILE.summary_line()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MobileError {
    NotFound,
    Closed,
    Storage(String),
}

impl fmt::Display for MobileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("db not found"),
            Self::Closed => f.write_str("instance closed"),
            Self::Storage(message) => write!(f, "storage error: {message}"),
        }
    }
}

impl std::error::Error for MobileError {}

pub struct MobileInstance {
    data_dir: PathBuf,
    _guard: DataDir,
    app: Option<AppService>,
}

impl MobileInstance {
    pub fn open(data_dir: &Path) -> Result<Self, MobileError> {
        let db = data_dir.join(MESSAGES_DB_FILE);
        if !db.exists() {
            return Err(MobileError::NotFound);
        }
        let guard =
            DataDir::open_read_only(data_dir).map_err(|e| MobileError::Storage(e.to_string()))?;
        let app = AppService::open_local(
            &guard,
            Arc::new(JsonBindingRepository::from_data_dir(&guard)),
            Arc::new(OperationRepository::from_data_dir(&guard, OPERATIONS_FILE)),
            Arc::new(SystemClock),
            Arc::new(SqliteMessageStoreFactory::new(guard.root())),
            Arc::new(UnavailableHostingRepository),
        );
        app.snapshot()
            .map_err(|e| MobileError::Storage(e.to_string()))?;
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            _guard: guard,
            app: Some(app),
        })
    }

    pub fn snapshot(&self) -> Result<NodeSnapshot, MobileError> {
        let app = self.app.as_ref().ok_or(MobileError::Closed)?;
        app.snapshot()
            .map_err(|e| MobileError::Storage(e.to_string()))
    }

    pub fn close(&mut self) {
        self.app = None;
    }

    pub fn is_open(&self) -> bool {
        self.app.is_some()
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}
