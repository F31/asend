## Why

调度队列中过期工作若无回收会长期占用项数/字节/Tx 槽额度，影响新任务；需要按 queued_at 主动回收并归还预算。

## What Changes

- 新增 `TrafficScheduler::reclaim_expired(now, max_age)`：移除三类队列中 `queued_at <= now - max_age` 的排队项，释放控制/应用/Tx 槽预算，并累计 `expired_reclaimed`。
- 新增旧控制/应用/数据项与新鲜应用项混合测试，验证只回收旧项并归还全部预算。

## Capabilities
### New Capabilities
- `m0-4-queue-reclaim`: 调度队列超时回收与预算归还。

## Impact
- 修改 `scheduler.rs`；扩展 `tests/m0_4_scheduler.rs`；更新 WORK/OpenSpec。
