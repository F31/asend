## Why

D 数据队列按全局 FIFO 取批，同一端点的多个块可连续抢占其他端点；D03 要求文件按主体轮转，单轮最多处理一个块后让出。

## What Changes

- 调度器全局 D 队列取批按端点轮转（优先选择不同于上一个端点的队首项），端点过滤取批保持原行为。
- 新增全局数据队列 A/B/A 轮转测试。

## Capabilities
### New Capabilities
- `m0-4-data-fair`: D 端点轮转公平。

## Impact
- 修改 `scheduler.rs`；扩展 `tests/m0_4_endpoint_isolation.rs`；更新 WORK/OpenSpec。
