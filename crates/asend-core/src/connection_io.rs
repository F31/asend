use std::time::SystemTime;

use crate::business::{BusinessConnection, BusinessError};
#[cfg(feature = "transfer")]
use crate::data::DataChannel;
use crate::driver::pump_business_for;
#[cfg(feature = "transfer")]
use crate::driver::pump_data_for;
use crate::scheduler::TrafficScheduler;
use asend_kernel::FileError;
use asend_kernel::Subject;
use asend_kernel::{Lifecycle, LoadError};
#[cfg(feature = "transfer")]
use asend_protocol::Hello;
use asend_protocol::Message;

impl From<BusinessError> for FileError {
    fn from(value: BusinessError) -> Self {
        Self::Io(value.to_string())
    }
}

struct ScheduleContext<'a> {
    scheduler: &'a TrafficScheduler,
    endpoint: [u8; 16],
    target: Subject,
}

pub(crate) struct ConnectionIo<'a> {
    control: &'a mut BusinessConnection,
    schedule: Option<ScheduleContext<'a>>,
}

impl<'a> ConnectionIo<'a> {
    pub(crate) fn scheduled(
        control: &'a mut BusinessConnection,
        scheduler: &'a TrafficScheduler,
        endpoint: [u8; 16],
        target: Subject,
    ) -> Self {
        Self {
            control,
            schedule: Some(ScheduleContext {
                scheduler,
                endpoint,
                target,
            }),
        }
    }

    fn check_after_pump(
        scheduler: &TrafficScheduler,
        target: &Subject,
        block_requires_running: bool,
    ) -> Result<(), FileError> {
        let load = scheduler.load();
        let lifecycle = load.lifecycle();
        if lifecycle == Lifecycle::Stopped
            || (block_requires_running && lifecycle != Lifecycle::Running)
        {
            return Err(FileError::Load(LoadError::Busy));
        }
        load.check_write(target)?;
        Ok(())
    }

    pub(crate) async fn send(&mut self, message: &Message) -> Result<(), FileError> {
        let Some(ctx) = self.schedule.as_mut() else {
            self.control.send(message).await?;
            return Ok(());
        };
        let cloned = message.clone();
        ctx.scheduler
            .submit_classified_message(ctx.endpoint, ctx.target, cloned, SystemTime::now())
            .map_err(FileError::Load)?;
        pump_business_for(self.control, ctx.scheduler, ctx.endpoint, usize::MAX).await?;
        Self::check_after_pump(ctx.scheduler, &ctx.target, false)
    }

    #[cfg(feature = "transfer")]
    pub(crate) async fn send_data(
        &mut self,
        data: &mut DataChannel,
        message: Message,
    ) -> Result<(), FileError> {
        let Some(ctx) = self.schedule.as_mut() else {
            data.send(&message).await?;
            return Ok(());
        };
        let is_block = matches!(message, Message::Block(_));
        ctx.scheduler
            .submit_classified_message(ctx.endpoint, ctx.target, message, SystemTime::now())
            .map_err(FileError::Load)?;
        pump_data_for(data, ctx.scheduler, ctx.endpoint, usize::MAX).await?;
        Self::check_after_pump(ctx.scheduler, &ctx.target, is_block)
    }

    pub(crate) async fn receive(&mut self) -> Result<Message, FileError> {
        Ok(self.control.receive().await?)
    }

    #[cfg(feature = "transfer")]
    pub(crate) fn peer_hello(&self) -> &Hello {
        self.control.peer_hello()
    }

    #[cfg(feature = "transfer")]
    pub(crate) fn connection_id(&self) -> [u8; 32] {
        self.control.connection_id()
    }
}
