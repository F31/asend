# m1-node-core-handler Specification

## Purpose
TBD - created by archiving change m1-node-core-handler. Update Purpose after archive.
## Requirements
### Requirement: 共享核心会话处理
核心 `handle_message` MUST 处理 Ping/Pong 事件；Envelope MUST 通过 MessageStore 落库/去重并在需要时发送 Receipt；可识别校验错误 MUST 按 Expired=4、拒绝=3 回执；其他存储错误 MUST 返回 Envelope 错误；未知消息 MUST 返回 Unsupported 事件；发送失败 MUST 返回 Connection 错误。

#### Scenario: CLI 通过核心处理消息
- **WHEN** 运行既有 node/send CLI 集成测试（Ping、Envelope、重复、重启去重、拒绝、等级1/2/3、配对）
- **THEN** 所有行为断言保持通过，CLI 仅负责日志与连接编排

