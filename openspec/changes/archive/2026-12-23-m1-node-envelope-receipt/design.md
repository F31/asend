## Context
MessageStore 已实现 receive_envelope 校验/去重/回执；Node CLI 已有业务会话与 data-dir。本卡只接单接收端 envelope 接收，不做发送/重试/群组。

## Goals / Non-Goals
**Goals:** messages.db 共享存储；Envelope 校验与本地 subject 绑定；durable receipt 回发；去重与重启持久化；日志仅元数据。
**Non-Goals:** outbound 队列/重试/Receipt 应用、群组消息、投递级别1/2语义扩展、失败/过期指标、存储容量限制/清理、配对流程、双机验收。

## Decisions
1. 连接建立时从已验证 peer Hello 取 origin Subject（16字节），本地 Subject 来自 CLI --domain/--peer；不信任 Envelope target 之外的字段。
2. 使用 Arc<MessageStore> 跨连接共享，SQLite 既有 WAL/FULL/去重事务；回执发送失败关闭连接；存储拒绝关闭连接不输出正文。
3. 打印仅 duplicate/count/receipt 布尔与 Ping nonce，不记录 Envelope 内容或完整消息。
