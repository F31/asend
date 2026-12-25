pub(crate) fn open_app(data_dir: &DataDir) -> AppService {
    AppService::open(
        data_dir,
        Arc::new(JsonBindingRepository::from_data_dir(data_dir)),
        Arc::new(OperationRepository::from_data_dir(
            data_dir,
            OPERATIONS_FILE,
        )),
        Arc::new(SystemClock),
        Arc::new(SqliteMessageStoreFactory::new(data_dir.root())),
        Arc::new(SqliteTransferFactory::new(data_dir.root())),
    )
}

use crate::prelude::*;
use crate::*;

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
