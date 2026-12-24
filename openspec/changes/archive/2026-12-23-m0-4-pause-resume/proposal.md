## Why

调度器只有关机暂停会丢弃排队项；缺少可恢复暂停，P4 文件类等排队工作无法在恢复后重新入轮（D03 K05.4）。

## What Changes

- TrafficScheduler 新增 pause_queued(): 摘出控制/应用/数据排队项到 paused，释放对应预算，保留项原始顺序与类别；drain 不再可见。
- 新增 resume_paused(): 要求 Lifecycle::Running，重新申请预算并整体入队；撤权项丢弃计入 dropped_revoked；预算失败整体回滚，暂停项保持。
- revoke 清理暂停项；关机暂停统计含已暂停项；QueueStats 增 paused_items。
- 新增暂停恢复/撤权/预算失败回滚测试。

## Capabilities
### New Capabilities
- `m0-4-pause-resume`: 可恢复暂停队列再入调度轮次。

## Impact
- 修改 `scheduler.rs` 与 `tests/m0_4_scheduler.rs`；更新 WORK/OpenSpec。
