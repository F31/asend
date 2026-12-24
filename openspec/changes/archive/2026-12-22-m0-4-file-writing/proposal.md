## Why

接收端进入 WRITING 后只等待数据块，控制通道上的 STATUS/CANCEL 无法被处理，取消需等数据超时或断开。需要在保持数据块读取进度的同时并发处理控制帧。

## What Changes

- WRITING 数据循环改为在 D 接收与 C 控制接收之间 select（数据优先）：
  - STATUS 回当前状态并继续读取同一数据流；
  - CANCEL 落库 CANCELLED、回 STATE 后结束；
  - 其他控制帧拒绝；
  - 数据接收 future 可取消安全（DataReadHalf 缓冲保留）。
- 新增测试：连接 D 并发送 OPEN+首个 BLOCK 后，经控制通道查询得 Writing，再 CANCEL 得 Cancelled，任务取消。

## Capabilities
### New Capabilities
- `m0-4-file-writing`: 文件写入阶段并发处理控制帧。

## Impact
- 修改 `transfer/receive.rs`；新增 `tests/m0_4_file_writing.rs`；更新 WORK/OpenSpec。
