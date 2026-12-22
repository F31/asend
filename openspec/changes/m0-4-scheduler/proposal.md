## Why

M0.4b 已接入撤权/额度/退出到发送路径，但仍缺有界调度队列、P0 预留优先、P1～P4 DRR 与拥塞并发联动。需先交付可测试调度核心，才能接入实时连接循环并做正式基准。

## What Changes

- 新增 scheduler：有界队列、P0 突发限制、P1～P4 DRR（8/4/2/1，4KiB 量子）、端点轮转、拥塞并发 in-flight 限制、撤权清队列、退出暂停、额度持有/释放。
- NodeBudget 增队列用 acquire/release 与峰值统计补齐。

## Capabilities
### New Capabilities
- `m0-4-scheduler`: 有界调度队列、DRR 与拥塞并发联动。

## Impact
- 新增 `scheduler.rs`、`tests/m0_4_scheduler.rs`；修改 `load.rs`、`lib.rs`、`WORK.md`。
- 接入实时连接循环、自动压力采样、每端点额度队列、DRR 借用、进程信号退出、正式基准/双机/断电/Windows/NFC 不在本卡。
