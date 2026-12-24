# m0-4-file-wait-d Specification

## Purpose
TBD - created by archiving change m0-4-file-wait-d. Update Purpose after archive.
## Requirements
### Requirement: 等待 D 时处理 STATUS/CANCEL
接收端在等待数据连接期间 MUST 并发处理控制帧：STATUS MUST 返回当前状态并继续等待 D；CANCEL MUST 将任务置为 CANCELLED、回 STATE(CANCELLED) 并结束；其他控制帧 MUST 拒绝；MUST 不丢失进行中的 accept 等待。

#### Scenario: 未连接 D 时查询后取消
- **WHEN** 发送 Offer/Manifest 并收到 ACCEPT 后不连接 D，发送 STATUS 再发送 CANCEL
- **THEN** 收到 State(ARMED, epoch 1) 后收到 State(CANCELLED)；接收任务返回错误且存储状态 CANCELLED

