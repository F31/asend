# m0-4-file-writing Specification

## Purpose
TBD - created by archiving change m0-4-file-writing. Update Purpose after archive.
## Requirements
### Requirement: WRITING 阶段并发控制
接收端在 WRITING 数据循环中 MUST 并发处理控制帧：STATUS MUST 返回当前状态并继续接收数据；CANCEL MUST 持久化 CANCELLED、回 STATE(CANCELLED) 并结束；其他控制帧 MUST 拒绝；数据块处理语义 MUST 保持不变。

#### Scenario: 写入中查询后取消
- **WHEN** 发送 OPEN 与首个 BLOCK 后，经控制发送 STATUS 再发送 CANCEL
- **THEN** 收到 State(Writing, epoch 1) 后收到 State(Cancelled, epoch 1)；接收任务返回错误且存储状态 CANCELLED

