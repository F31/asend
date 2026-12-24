use crate::business::{BusinessConnection, BusinessError, BusinessWriteHalf};
use crate::data::{DataChannel, DataWriteHalf};
use crate::files::FileError;
use crate::load::{Lifecycle, LoadControl};
use crate::protocol::Message;
use crate::scheduler::{ScheduledWork, TrafficScheduler};

pub trait BusinessSink {
    fn send_message(
        &mut self,
        message: &Message,
    ) -> impl std::future::Future<Output = Result<(), BusinessError>> + Send;
}

pub trait DataSink {
    fn send_data_message(
        &mut self,
        message: &Message,
    ) -> impl std::future::Future<Output = Result<(), FileError>> + Send;
}

impl DataSink for DataChannel {
    #[allow(clippy::manual_async_fn)]
    fn send_data_message(
        &mut self,
        message: &Message,
    ) -> impl std::future::Future<Output = Result<(), FileError>> + Send {
        async move { self.send(message).await }
    }
}

impl DataSink for DataWriteHalf {
    #[allow(clippy::manual_async_fn)]
    fn send_data_message(
        &mut self,
        message: &Message,
    ) -> impl std::future::Future<Output = Result<(), FileError>> + Send {
        async move { self.send(message).await }
    }
}

impl BusinessSink for BusinessConnection {
    #[allow(clippy::manual_async_fn)]
    fn send_message(
        &mut self,
        message: &Message,
    ) -> impl std::future::Future<Output = Result<(), BusinessError>> + Send {
        async move { self.send(message).await }
    }
}

impl BusinessSink for BusinessWriteHalf {
    #[allow(clippy::manual_async_fn)]
    fn send_message(
        &mut self,
        message: &Message,
    ) -> impl std::future::Future<Output = Result<(), BusinessError>> + Send {
        async move { self.send(message).await }
    }
}

fn work_allowed(load: &LoadControl, work: &ScheduledWork, data: bool) -> bool {
    let lifecycle = load.lifecycle();
    if lifecycle == Lifecycle::Stopped || load.check_write(&work.target).is_err() {
        return false;
    }
    if let Some(message) = work.message.as_ref() {
        if data {
            return message.is_data_channel()
                && (!matches!(message, Message::Block(_)) || lifecycle == Lifecycle::Running);
        }
        return !message.is_data_channel()
            && (!matches!(message, Message::Envelope(_)) || lifecycle == Lifecycle::Running);
    }
    !data
}

async fn pump_business_batch<S: BusinessSink>(
    conn: &mut S,
    scheduler: &TrafficScheduler,
    endpoint: Option<[u8; 16]>,
    limit: usize,
) -> Result<usize, BusinessError> {
    let batch = match endpoint {
        Some(ep) => scheduler.drain_batch_for(ep, limit),
        None => scheduler.drain_batch(limit),
    };
    let mut sent = 0usize;
    let mut failure = None;
    for work in batch {
        if failure.is_some() || !work_allowed(scheduler.load(), &work, false) {
            scheduler.complete(&work);
            continue;
        }
        let Some(message) = work.message.as_ref() else {
            scheduler.complete(&work);
            continue;
        };
        let result = conn.send_message(message).await;
        scheduler.complete(&work);
        match result {
            Ok(()) => sent += 1,
            Err(error) => failure = Some(error),
        }
    }
    scheduler.sample_pressure(std::time::SystemTime::now());
    match failure {
        Some(error) => Err(error),
        None => Ok(sent),
    }
}

pub async fn pump_data_once<D: DataSink>(
    data: &mut D,
    scheduler: &TrafficScheduler,
    limit: usize,
) -> Result<usize, FileError> {
    pump_data_batch(data, scheduler, None, limit).await
}

pub async fn pump_data_for<D: DataSink>(
    data: &mut D,
    scheduler: &TrafficScheduler,
    endpoint: [u8; 16],
    limit: usize,
) -> Result<usize, FileError> {
    pump_data_batch(data, scheduler, Some(endpoint), limit).await
}

pub async fn pump_business_once<S: BusinessSink>(
    conn: &mut S,
    scheduler: &TrafficScheduler,
    limit: usize,
) -> Result<usize, BusinessError> {
    pump_business_batch(conn, scheduler, None, limit).await
}

pub async fn pump_business_for<S: BusinessSink>(
    conn: &mut S,
    scheduler: &TrafficScheduler,
    endpoint: [u8; 16],
    limit: usize,
) -> Result<usize, BusinessError> {
    pump_business_batch(conn, scheduler, Some(endpoint), limit).await
}

async fn pump_data_batch<D: DataSink>(
    data: &mut D,
    scheduler: &TrafficScheduler,
    endpoint: Option<[u8; 16]>,
    limit: usize,
) -> Result<usize, FileError> {
    let batch = match endpoint {
        Some(ep) => scheduler.drain_data_batch_for(ep, limit),
        None => scheduler.drain_data_batch(limit),
    };
    let mut sent = 0usize;
    let mut failure = None;
    for work in batch {
        if failure.is_some() || !work_allowed(scheduler.load(), &work, true) {
            scheduler.complete(&work);
            continue;
        }
        let Some(message) = work.message.as_ref() else {
            scheduler.complete(&work);
            continue;
        };
        let result = data.send_data_message(message).await;
        scheduler.complete(&work);
        match result {
            Ok(()) => sent += 1,
            Err(error) => failure = Some(error),
        }
    }
    scheduler.sample_pressure(std::time::SystemTime::now());
    match failure {
        Some(error) => Err(error),
        None => Ok(sent),
    }
}
