use std::time::{Duration, SystemTime};

use tokio::sync::{mpsc, oneshot, watch};

use crate::business::{BusinessConnection, BusinessError};
use crate::data::DataChannel;
use crate::driver::{pump_business_for, pump_data_for};
use crate::files::FileError;
use crate::load::LoadError;
use crate::protocol::Message;
use crate::scheduler::TrafficScheduler;
use crate::storage::Subject;

const INBOX_CAPACITY: usize = 64;
const COMMAND_CAPACITY: usize = 64;
const PUMP_BATCH: usize = 64;

type Outgoing = (Message, oneshot::Sender<Result<(), BusinessError>>);
type DataOutgoing = (Message, oneshot::Sender<Result<(), FileError>>);

pub struct BusinessDuplex {
    incoming: mpsc::Receiver<Result<Message, BusinessError>>,
    outgoing: mpsc::Sender<Outgoing>,
    stop: watch::Sender<bool>,
    reader_task: tokio::task::JoinHandle<()>,
    writer_task: tokio::task::JoinHandle<()>,
}

impl BusinessDuplex {
    pub fn start(
        conn: BusinessConnection,
        scheduler: TrafficScheduler,
        endpoint: [u8; 16],
        target: Subject,
        tick: Duration,
    ) -> Result<Self, BusinessError> {
        if tick.is_zero() {
            return Err(BusinessError::Load(LoadError::InvalidSize));
        }
        let (mut reader, mut writer) = conn.into_split();
        let (incoming_tx, incoming) = mpsc::channel(INBOX_CAPACITY);
        let (outgoing, mut outgoing_rx) = mpsc::channel::<Outgoing>(COMMAND_CAPACITY);
        let (stop, mut read_stop) = watch::channel(false);
        let mut write_stop = stop.subscribe();
        let reader_stop = stop.clone();
        let reader_task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    changed = read_stop.changed() => {
                        if changed.is_err() || *read_stop.borrow() {
                            break;
                        }
                    }
                    result = reader.receive() => {
                        let is_err = result.is_err();
                        if incoming_tx.send(result).await.is_err() {
                            break;
                        }
                        if is_err {
                            let _ = reader_stop.send(true);
                            break;
                        }
                    }
                }
            }
        });
        let writer_task = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(tick);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    changed = write_stop.changed() => {
                        if changed.is_err() || *write_stop.borrow() {
                            break;
                        }
                    }
                    _ = ticker.tick() => {
                        let _ = pump_business_for(&mut writer, &scheduler, endpoint, PUMP_BATCH).await;
                        scheduler.sample_pressure(SystemTime::now());
                    }
                    command = outgoing_rx.recv() => {
                        let Some((message, reply)) = command else { break };
                        let result = async {
                            scheduler
                                .submit_classified_message(endpoint, target, message, SystemTime::now())
                                .map_err(BusinessError::from)?;
                            let sent = pump_business_for(&mut writer, &scheduler, endpoint, PUMP_BATCH).await?;
                            if sent == 0 {
                                return Err(BusinessError::Load(LoadError::Busy));
                            }
                            Ok(())
                        }
                        .await;
                        let _ = reply.send(result);
                    }
                }
            }
        });
        Ok(Self {
            incoming,
            outgoing,
            stop,
            reader_task,
            writer_task,
        })
    }

    pub async fn send(&self, message: Message) -> Result<(), BusinessError> {
        let (reply, response) = oneshot::channel();
        self.outgoing
            .send((message, reply))
            .await
            .map_err(|_| BusinessError::Io("duplex writer closed".into()))?;
        response
            .await
            .map_err(|_| BusinessError::Io("duplex writer closed".into()))?
    }

    pub async fn receive(&mut self) -> Result<Message, BusinessError> {
        match self.incoming.recv().await {
            Some(result) => result,
            None => Err(BusinessError::Io("duplex reader closed".into())),
        }
    }

    pub async fn shutdown(self) {
        let _ = self.stop.send(true);
        let _ = self.reader_task.await;
        let _ = self.writer_task.await;
    }
}

pub struct DataDuplex {
    incoming: mpsc::Receiver<Result<Message, FileError>>,
    outgoing: mpsc::Sender<DataOutgoing>,
    stop: watch::Sender<bool>,
    reader_task: tokio::task::JoinHandle<()>,
    writer_task: tokio::task::JoinHandle<()>,
}

impl DataDuplex {
    pub fn start(
        channel: DataChannel,
        scheduler: TrafficScheduler,
        endpoint: [u8; 16],
        target: Subject,
        tick: Duration,
    ) -> Result<Self, FileError> {
        if tick.is_zero() {
            return Err(FileError::Load(LoadError::InvalidSize));
        }
        let (mut reader, mut writer) = channel.into_split();
        let (incoming_tx, incoming) = mpsc::channel(INBOX_CAPACITY);
        let (outgoing, mut outgoing_rx) = mpsc::channel::<DataOutgoing>(COMMAND_CAPACITY);
        let (stop, mut read_stop) = watch::channel(false);
        let mut write_stop = stop.subscribe();
        let reader_stop = stop.clone();
        let reader_task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    changed = read_stop.changed() => {
                        if changed.is_err() || *read_stop.borrow() {
                            break;
                        }
                    }
                    result = reader.receive() => {
                        let is_err = result.is_err();
                        if incoming_tx.send(result).await.is_err() {
                            break;
                        }
                        if is_err {
                            let _ = reader_stop.send(true);
                            break;
                        }
                    }
                }
            }
        });
        let writer_task = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(tick);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    changed = write_stop.changed() => {
                        if changed.is_err() || *write_stop.borrow() {
                            break;
                        }
                    }
                    _ = ticker.tick() => {
                        let _ = pump_data_for(&mut writer, &scheduler, endpoint, PUMP_BATCH).await;
                        scheduler.sample_pressure(SystemTime::now());
                    }
                    command = outgoing_rx.recv() => {
                        let Some((message, reply)) = command else { break };
                        let result = async {
                            scheduler
                                .submit_classified_message(endpoint, target, message, SystemTime::now())
                                .map_err(FileError::Load)?;
                            let sent = pump_data_for(&mut writer, &scheduler, endpoint, PUMP_BATCH).await?;
                            if sent == 0 {
                                return Err(FileError::Load(LoadError::Busy));
                            }
                            Ok(())
                        }
                        .await;
                        let _ = reply.send(result);
                    }
                }
            }
        });
        Ok(Self {
            incoming,
            outgoing,
            stop,
            reader_task,
            writer_task,
        })
    }

    pub async fn send(&self, message: Message) -> Result<(), FileError> {
        let (reply, response) = oneshot::channel();
        self.outgoing
            .send((message, reply))
            .await
            .map_err(|_| FileError::Io("data duplex writer closed".into()))?;
        response
            .await
            .map_err(|_| FileError::Io("data duplex writer closed".into()))?
    }

    pub async fn receive(&mut self) -> Result<Message, FileError> {
        match self.incoming.recv().await {
            Some(result) => result,
            None => Err(FileError::Io("data duplex reader closed".into())),
        }
    }

    pub async fn shutdown(self) {
        let _ = self.stop.send(true);
        let _ = self.reader_task.await;
        let _ = self.writer_task.await;
    }
}
