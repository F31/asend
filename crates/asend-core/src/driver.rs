use crate::business::{BusinessConnection, BusinessError};
use crate::load::Lifecycle;
use crate::protocol::Message;
use crate::scheduler::TrafficScheduler;

pub async fn pump_business_once(
    conn: &mut BusinessConnection,
    scheduler: &mut TrafficScheduler,
    limit: usize,
) -> Result<usize, BusinessError> {
    let batch = scheduler.drain_batch(limit);
    let mut sent = 0usize;
    for work in batch {
        let allowed = {
            let load = scheduler.load();
            let lifecycle = load.lifecycle();
            let lifecycle_ok = lifecycle == Lifecycle::Running
                || !matches!(work.message, Some(Message::Envelope(_)));
            lifecycle_ok && load.check_write(&work.target).is_ok()
        };
        if !allowed {
            scheduler.complete(&work);
            continue;
        }
        if let Some(message) = work.message.as_ref() {
            let result = conn.send(message).await;
            scheduler.complete(&work);
            result?;
            sent += 1;
        } else {
            scheduler.complete(&work);
        }
    }
    scheduler.sample_pressure(std::time::SystemTime::now());
    Ok(sent)
}
