//! Bounded single-writer worker and read-only connection wrapper for SQLite.
//!
//! Writer callers submit short transaction closures to one worker thread with a
//! bounded queue. Readers use a separate read-only connection so queries cannot
//! initialize or mutate storage.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use rusqlite::Connection;

#[derive(Debug)]
pub enum SqliteQueueError<E> {
    Busy,
    Closed,
    Operation(E),
}

impl<E: fmt::Display> fmt::Display for SqliteQueueError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => f.write_str("sqlite write queue is full"),
            Self::Closed => f.write_str("sqlite write worker is closed"),
            Self::Operation(error) => write!(f, "{error}"),
        }
    }
}

type Job = Box<dyn FnOnce(&mut Connection) + Send + 'static>;

struct WriterInner {
    sender: Mutex<Option<SyncSender<Job>>>,
    handle: Mutex<Option<JoinHandle<()>>>,
    capacity: usize,
}

impl Drop for WriterInner {
    fn drop(&mut self) {
        {
            let mut sender = self
                .sender
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *sender = None;
        }
        if let Some(handle) = self
            .handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
        {
            let _ = handle.join();
        }
    }
}

#[derive(Clone)]
pub struct SqliteWriter {
    inner: Arc<WriterInner>,
}

impl SqliteWriter {
    pub fn spawn(mut connection: Connection, capacity: usize) -> Result<Self, String> {
        if capacity == 0 {
            return Err("sqlite write queue capacity must be positive".to_string());
        }
        let (sender, receiver) = sync_channel::<Job>(capacity);
        let name = format!("asend-sqlite-writer-{}", std::process::id());
        let handle = thread::Builder::new()
            .name(name)
            .spawn(move || {
                while let Ok(job) = receiver.recv() {
                    job(&mut connection);
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            inner: Arc::new(WriterInner {
                sender: Mutex::new(Some(sender)),
                handle: Mutex::new(Some(handle)),
                capacity,
            }),
        })
    }

    pub fn capacity(&self) -> usize {
        self.inner.capacity
    }

    pub fn execute<T, E, F>(&self, operation: F) -> Result<T, SqliteQueueError<E>>
    where
        T: Send + 'static,
        E: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, E> + Send + 'static,
    {
        let sender = {
            let sender = self
                .inner
                .sender
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            sender.as_ref().cloned()
        }
        .ok_or(SqliteQueueError::Closed)?;
        let (response_tx, response_rx) = sync_channel::<Result<T, E>>(1);
        let job: Job = Box::new(move |connection| {
            let result = operation(connection);
            let _ = response_tx.send(result);
        });
        match sender.try_send(job) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => return Err(SqliteQueueError::Busy),
            Err(TrySendError::Disconnected(_)) => return Err(SqliteQueueError::Closed),
        }
        response_rx
            .recv()
            .map_err(|_| SqliteQueueError::Closed)?
            .map_err(SqliteQueueError::Operation)
    }
}

pub(crate) struct SqliteReader {
    conn: Mutex<Connection>,
    queries: AtomicU64,
}

impl SqliteReader {
    pub(crate) fn new(conn: Connection) -> Self {
        Self {
            conn: Mutex::new(conn),
            queries: AtomicU64::new(0),
        }
    }

    pub(crate) fn execute<T, E, F>(&self, operation: F) -> Result<T, E>
    where
        F: FnOnce(&Connection) -> Result<T, E>,
    {
        self.queries.fetch_add(1, Ordering::Relaxed);
        let conn = self
            .conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        operation(&conn)
    }

    pub(crate) fn query_count(&self) -> u64 {
        self.queries.load(Ordering::Relaxed)
    }
}
