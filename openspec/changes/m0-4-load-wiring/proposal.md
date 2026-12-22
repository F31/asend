## Why

M0.4 核心已完成但未接入真实发送路径；需要把额度、目标撤权、退出生命周期接入 BusinessConnection 与 DataChannel，并在真实发送路径上复测混合回环。

## What Changes

- LoadControl 统一 budget/congestion/revocation/shutdown 与峰值统计。
- BusinessConnection/DataChannel 增 attach_load，发送前检查退出/撤权并预留额度，写后释放。
- 混合回环测试改用真实发送路径并记录观察值。

## Capabilities
### New Capabilities
- `m0-4-load-wiring`: 发送路径接入过载与撤权。

## Impact
- 修改 `load.rs`、`business.rs`、`data.rs`、`files.rs`、`tests/m0_4_load.rs`、`WORK.md`。
- 统一调度队列/自动拥塞降并发、进程信号退出、正式基准/双机/断电/Windows/NFC 不在本卡。
