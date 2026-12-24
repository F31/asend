use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use tokio::net::TcpListener;

use crate::business::{
    accept_business, bind_business_listener, BusinessConfig, BusinessConnection, BusinessError,
    ProviderPolicy,
};
use crate::identity::EndpointIdentity;
use crate::load::{LoadControl, LoadError, ShutdownReport};
use crate::pairing::BindingStore;
use crate::sampler::PressureSamplerTask;
use crate::scheduler::TrafficScheduler;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeConfig {
    pub concurrency: usize,
    pub sample_interval: Duration,
    pub shutdown_timeout: Duration,
    pub extensions_enabled: bool,
    pub auto_public: bool,
    pub contribute_uploads: bool,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            concurrency: 8,
            sample_interval: Duration::from_secs(1),
            shutdown_timeout: Duration::from_secs(5),
            extensions_enabled: false,
            auto_public: false,
            contribute_uploads: false,
        }
    }
}

pub struct NodeRuntime {
    config: RuntimeConfig,
    load: Arc<LoadControl>,
    scheduler: TrafficScheduler,
    sampler: Option<PressureSamplerTask>,
    listener: Option<TcpListener>,
}

impl NodeRuntime {
    pub fn start(config: RuntimeConfig) -> Result<Self, LoadError> {
        if config.concurrency == 0
            || config.sample_interval.is_zero()
            || config.shutdown_timeout.is_zero()
        {
            return Err(LoadError::InvalidSize);
        }
        let load = Arc::new(LoadControl::new(config.concurrency));
        let scheduler = TrafficScheduler::new(load.clone());
        let sampler = PressureSamplerTask::spawn(scheduler.clone(), config.sample_interval)?;
        Ok(Self {
            config,
            load,
            scheduler,
            sampler: Some(sampler),
            listener: None,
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

    pub async fn listen(&mut self, addr: SocketAddr) -> Result<SocketAddr, BusinessError> {
        let listener = bind_business_listener(addr, &ProviderPolicy::default()).await?;
        let local = listener
            .local_addr()
            .map_err(|e| BusinessError::Io(e.to_string()))?;
        self.listener = Some(listener);
        Ok(local)
    }

    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.listener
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
            .as_ref()
            .ok_or_else(|| BusinessError::Io("listener not bound".to_string()))?;
        accept_business(
            listener,
            policy,
            identity,
            config,
            expected_remote_pin,
            revoked,
            bindings,
            now,
        )
        .await
    }

    pub async fn shutdown(mut self, now: SystemTime) -> Result<ShutdownReport, LoadError> {
        self.listener.take();
        if let Some(sampler) = self.sampler.take() {
            sampler.shutdown().await;
        }
        self.load
            .begin_shutdown_at(now, self.config.shutdown_timeout)?;
        self.scheduler.pause_queued_on_shutdown();
        self.load.save_checkpoint()?;
        self.load.finish_shutdown_at(now)
    }
}
