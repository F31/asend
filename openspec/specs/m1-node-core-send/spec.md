# m1-node-core-send Specification

## Purpose
TBD - created by archiving change m1-node-core-send. Update Purpose after archive.
## Requirements
### Requirement: 共用核心发送
核心 `send_envelope` MUST 完成连接与 Envelope 发送；等级1 MUST 调 complete_local_write 并返回 LocalWrite；等级2/3 MUST 等待同 message_id Receipt 并 apply_receipt 返回对应状态/result/endpoint；错误 MUST 分类为 Connect/Send/Receipt/Store。

#### Scenario: CLI 发送路径回归
- **WHEN** 运行全部 CLI send 集成测试（等级1/2/3、拒绝、重试失败保留Queued、配对后发送）
- **THEN** 全部行为与错误断言保持通过，CLI 仅保留参数/重试/日志/持久化准备

