## Why

调度器此前只记录在途数量，drain 后工作脱离跟踪；无法取消/超时回收在途工作，迟到 complete 还可能重复释放预算。缺少单连接混合控制/应用到多端点公平的统一回归测试。

## What Changes

- ScheduledWork 增 started_at；SchedulerInner 用 HashMap<id, InFlightWork> 跟踪在途类型/端点/字节/开始时间。
- complete 仅释放已登记在途项，迟到/重复 complete 幂等；新增 cancel_in_flight(id) 与 expire_in_flight_at(now,max_age) 取消并归还控制/应用/Tx 槽预算，QueueStats 增 cancelled_in_flight。
- TrafficScheduler 增 with_in_flight_timeout(max_age) 并接入 sample_pressure 自动超时取消。
- 新增在途超时/显式取消/重复 complete 幂等与混合任务公平测试。

## Capabilities
### New Capabilities
- `m0-4-inflight-cancel`: 在途工作超时/取消回收与幂等完成。

## Impact
- 修改 `scheduler.rs`、`tests/m0_4_scheduler.rs`；更新 WORK/OpenSpec。
