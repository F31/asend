## Why

接收端在 ARMED 状态等待数据连接 OPEN 时只 await `DataChannel::accept`，期间到来的 STATUS/CANCEL 无法处理；CANCEL 会被卡住直到 D 超时。需要在保留 accept 进度的同时并发处理控制帧。

## What Changes

- `receive_file_transfer_io` 等待 D 时用固定 pin 的 accept future 与控制接收 `select!`（control 优先）：
  - STATUS 回当前状态并继续等待 D；
  - CANCEL 持久化 CANCELLED、回 STATE 并结束传输；
  - 其他控制帧仍拒绝。
- 业务写帧补 TLS flush，避免发送控制帧后立即关闭连接丢失尾帧。
- 新增测试：不连接 D，先发 STATUS 得 ARMED，再发 CANCEL 得 CANCELLED，任务取消且无数据连接。

## Capabilities
### New Capabilities
- `m0-4-file-wait-d`: 等待数据通道期间并发处理控制帧。

## Impact
- 修改 `transfer/receive.rs`、`business.rs`；新增测试；更新 WORK/OpenSpec。
