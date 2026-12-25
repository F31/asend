use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use tokio::net::TcpListener;

use crate::data::{DataAcceptor, DataRouter};

use crate::business::{
    accept_business, bind_business_listener, BusinessConfig, BusinessConnection, BusinessError,
    ProviderPolicy,
};
use crate::sampler::PressureSamplerTask;
use crate::scheduler::TrafficScheduler;
use asend_kernel::config::RuntimeConfig;
use asend_kernel::BindingStore;
use asend_kernel::EndpointIdentity;
use asend_kernel::{LoadControl, LoadError, ShutdownReport};

#[derive(Clone)]
pub struct RuntimeContext {
    load: Arc<LoadControl>,
    scheduler: TrafficScheduler,
    data_router: DataRouter,
}

impl RuntimeContext {
    pub fn new(load: Arc<LoadControl>) -> Self {
        let scheduler = TrafficScheduler::new(load.clone());
        Self::from_parts(load, scheduler, DataRouter::new())
    }

    pub fn from_scheduler(scheduler: TrafficScheduler) -> Self {
        let load = scheduler.load().clone();
        Self::from_parts(load, scheduler, DataRouter::new())
    }

    pub fn from_load_and_scheduler(load: Arc<LoadControl>, scheduler: TrafficScheduler) -> Self {
        Self::from_parts(load, scheduler, DataRouter::new())
    }

    fn from_parts(
        load: Arc<LoadControl>,
        scheduler: TrafficScheduler,
        data_router: DataRouter,
    ) -> Self {
        Self {
            load,
            scheduler,
            data_router,
        }
    }

    pub fn load(&self) -> Arc<LoadControl> {
        self.load.clone()
    }

    pub fn scheduler(&self) -> TrafficScheduler {
        self.scheduler.clone()
    }

    pub fn data_router(&self) -> DataRouter {
        self.data_router.clone()
    }
}

pub struct NodeRuntime {
    config: RuntimeConfig,
    load: Arc<LoadControl>,
    scheduler: TrafficScheduler,
    sampler: Mutex<Option<PressureSamplerTask>>,
    listener: Mutex<Option<Arc<TcpListener>>>,
    data_router: DataRouter,
    data_listener: Mutex<Option<TcpListener>>,
    data_acceptor: Mutex<Option<DataAcceptor>>,
}

impl NodeRuntime {
    pub fn start(config: RuntimeConfig) -> Result<Self, LoadError> {
        config.validate().map_err(|_| LoadError::InvalidSize)?;
        let load = Arc::new(LoadControl::new(config.concurrency));
        let scheduler = TrafficScheduler::new(load.clone());
        let sampler = PressureSamplerTask::spawn(scheduler.clone(), config.sample_interval)?;
        Ok(Self {
            config,
            load,
            scheduler,
            sampler: Mutex::new(Some(sampler)),
            listener: Mutex::new(None),
            data_router: DataRouter::new(),
            data_listener: Mutex::new(None),
            data_acceptor: Mutex::new(None),
        })
    }

    pub fn config(&self) -> &RuntimeConfig {
        &self.config
    }

    pub fn load(&self) -> Arc<LoadControl> {
        self.load.clone()
    }

    pub fn scheduler(&self) -> TrafficScheduler {
        self.scheduler.clone()
    }

    pub fn context(&self) -> RuntimeContext {
        RuntimeContext::from_parts(
            self.load.clone(),
            self.scheduler.clone(),
            self.data_router.clone(),
        )
    }

    pub fn data_router(&self) -> DataRouter {
        self.data_router.clone()
    }

    pub async fn listen_data(&self, addr: SocketAddr) -> Result<SocketAddr, BusinessError> {
        let listener = TcpListener::bind(addr)
            .await
            .map_err(|error| BusinessError::Io(error.to_string()))?;
        let local = listener
            .local_addr()
            .map_err(|error| BusinessError::Io(error.to_string()))?;
        *self.data_listener.lock().expect("data listener lock") = Some(listener);
        Ok(local)
    }

    pub fn data_local_addr(&self) -> Option<SocketAddr> {
        self.data_listener
            .lock()
            .expect("data listener lock")
            .as_ref()
            .and_then(|listener| listener.local_addr().ok())
    }

    pub fn start_data_acceptor(
        &self,
        identity: Arc<EndpointIdentity>,
        revoked: Vec<[u8; 32]>,
    ) -> Result<(), BusinessError> {
        let mut acceptor = self.data_acceptor.lock().expect("data acceptor lock");
        if acceptor.is_some() {
            return Err(BusinessError::InvalidField("data acceptor already started"));
        }
        let listener = self
            .data_listener
            .lock()
            .expect("data listener lock")
            .take()
            .ok_or_else(|| BusinessError::Io("data listener not bound".to_string()))?;
        *acceptor = Some(DataAcceptor::start(
            listener,
            identity,
            revoked,
            self.data_router.clone(),
            self.load.clone(),
        ));
        Ok(())
    }

    pub fn reset_for_start(&self) -> Result<(), LoadError> {
        self.load.reset_for_start()?;
        let mut sampler = self.sampler.lock().expect("sampler lock");
        if sampler.is_none() {
            *sampler = Some(PressureSamplerTask::spawn(
                self.scheduler.clone(),
                self.config.sample_interval,
            )?);
        }
        Ok(())
    }

    pub async fn listen(&self, addr: SocketAddr) -> Result<SocketAddr, BusinessError> {
        let listener = bind_business_listener(addr, &ProviderPolicy::default()).await?;
        let local = listener
            .local_addr()
            .map_err(|e| BusinessError::Io(e.to_string()))?;
        *self.listener.lock().expect("listener lock") = Some(Arc::new(listener));
        Ok(local)
    }

    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.listener
            .lock()
            .expect("listener lock")
            .as_ref()
            .and_then(|listener| listener.local_addr().ok())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn accept_one(
        &self,
        policy: &ProviderPolicy,
        identity: &EndpointIdentity,
        config: &BusinessConfig,
        expected_remote_pin: Option<[u8; 32]>,
        revoked: &[[u8; 32]],
        bindings: &mut BindingStore,
        now: SystemTime,
    ) -> Result<BusinessConnection, BusinessError> {
        let listener = self
            .listener
            .lock()
            .expect("listener lock")
            .clone()
            .ok_or_else(|| BusinessError::Io("listener not bound".to_string()))?;
        let permit = self
            .load
            .try_acquire_connection()
            .map_err(BusinessError::Load)?;
        let mut connection = accept_business(
            listener.as_ref(),
            policy,
            identity,
            config,
            expected_remote_pin,
            revoked,
            bindings,
            now,
        )
        .await?;
        connection.attach_connection_permit(permit);
        Ok(connection)
    }

    pub async fn shutdown(&self, now: SystemTime) -> Result<ShutdownReport, LoadError> {
        self.listener.lock().expect("listener lock").take();
        let acceptor = self
            .data_acceptor
            .lock()
            .expect("data acceptor lock")
            .take();
        if let Some(acceptor) = acceptor {
            acceptor.shutdown().await;
        }
        let sampler = self.sampler.lock().expect("sampler lock").take();
        if let Some(sampler) = sampler {
            sampler.shutdown().await;
        }
        self.load
            .begin_shutdown_at(now, self.config.shutdown_timeout)?;
        self.scheduler.pause_queued_on_shutdown();
        self.load.save_checkpoint()?;
        self.load.finish_shutdown_at(now)
    }
}
