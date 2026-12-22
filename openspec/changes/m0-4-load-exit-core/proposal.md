## Why

M0.4 要求混合流量、过载、撤权与退出，记录 P99、峰值资源和失败，且原生路径不依赖外部组件。需先建立可测试的拥塞/额度/撤权/退出核心与本地混合观察。

## What Changes

- 新增 `load`：拥塞分级与迟滞、有界额度 RAII、撤权门、退出控制器。
- 新增本地混合回环测试记录延迟分位/峰值额度/失败/撤权停发，并明确非正式基准。

## Capabilities
### New Capabilities
- `m0-4-load-exit-core`: 混合负载、过载、撤权与退出核心。

## Impact
- 新增 `load.rs`、`tests/m0_4_load.rs`；修改 `lib.rs`、`WORK.md`。
- 实时调度器接入、正式 10GB/10000/3 轮双机基准、断电/Windows/NFC/独立实现互通不在本卡。
