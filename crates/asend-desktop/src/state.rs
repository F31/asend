use crate::prelude::*;
use crate::*;

pub(crate) fn open_app(data_dir: &DataDir) -> Result<AppService, String> {
    open_app_with_platform(data_dir, HostingPlatformConfig::default())
}

pub(crate) fn open_app_with_platform(
    data_dir: &DataDir,
    platform: HostingPlatformConfig,
) -> Result<AppService, String> {
    let factory = SqliteHostingFactory::new(data_dir.root());
    let hosting: Arc<dyn asend_kernel::HostingRepository> = if data_dir.is_writable() {
        factory
            .open()
            .map_err(|error| format!("hosting storage failed: {error}"))?
    } else if data_dir
        .root()
        .join(asend_kernel::config::HOSTING_DB_FILE)
        .exists()
    {
        factory
            .open_read_only()
            .map_err(|error| format!("hosting storage failed: {error}"))?
    } else {
        Arc::new(asend_core::app::UnavailableHostingRepository)
    };
    Ok(AppService::open(
        data_dir,
        Arc::new(JsonBindingRepository::from_data_dir(data_dir)),
        Arc::new(OperationRepository::from_data_dir(
            data_dir,
            OPERATIONS_FILE,
        )),
        Arc::new(SystemClock),
        Arc::new(SqliteMessageStoreFactory::new(data_dir.root())),
        Arc::new(SqliteTransferFactory::new(data_dir.root())),
        hosting,
    )
    .with_hosting_platform_config(platform))
}

pub(crate) struct ServerState {
    pub(crate) data_dir: PathBuf,
    pub(crate) app: AppService,
    pub(crate) runtime_engine: Arc<NodeRuntime>,
    pub(crate) token: String,
    pub(crate) allowed_hosts: Vec<String>,
    pub(crate) allowed_origins: Vec<String>,
    pub(crate) assistant_lock: Mutex<()>,
    pub(crate) runtime: Arc<TokioMutex<RuntimeHost>>,
    pub(crate) runtime_status: Arc<TokioMutex<RuntimeStatus>>,
    pub(crate) pairing_sessions: Arc<TokioMutex<HashMap<String, PairingChannel>>>,
}
