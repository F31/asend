## Why

M0.4c 调度核心与自动采样仍由调用方驱动，缺少真实连接发送闭环。需要把调度批次泵送到 BusinessConnection、在每个批次自动采样压力，并验证撤权/退出在真实发送中的效果。

## What Changes

- scheduler：负载 Message、排队字节、submit_*_message、sample_pressure（队列/字节/端点/在途/最老等待）。
- NodeBudget：max_endpoint_usage。
- 新增 driver::pump_business_once：批次复检生命周期/撤权、实际 send、complete 释放、批后采样。

## Capabilities
### New Capabilities
- `m0-4-pressure-driver`: 自动压力采样与调度驱动业务连接。

## Impact
- 修改 `load.rs`、`scheduler.rs`、新增 `driver.rs`、`tests/m0_4_driver.rs`、更新 `tests/m0_4_scheduler.rs`、`lib.rs`、`WORK.md`。
- D 通道/群组/文件控制面调度、周期定时采样、正式基准/双机/断电/Windows/NFC 不在本卡。
