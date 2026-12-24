## Why

当前 DRR 余额与 app 队列由所有端点共享，端点 A 耗尽/改变余额会影响端点 B 的优先级顺序；要求每端点独立额度队列与 DRR 状态。

## What Changes

- 将 app 队列与 deficits 封装为 EndpointDrr，SchedulerInner 用 HashMap<endpoint, EndpointDrr> + 端点轮转顺序维护；全局取批按端点轮转，定向取批仅操作该端点。
- 每个端点独立 DRR 补额/借用/余额上限；空端点状态清理；revoke/shutdown/reclaim/stats/pressure 遍历端点状态。
- 新增端点 A 消耗余额不影响端点 B 首批顺序测试。

## Capabilities
### New Capabilities
- `m0-4-endpoint-drr`: 端点独立 DRR 状态与队列。

## Impact
- 修改 `scheduler.rs`；扩展 `tests/m0_4_scheduler.rs`；更新 WORK/OpenSpec。
