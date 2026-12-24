## Context
MessageStore.receive_envelope 返回 StorageError；客户端 apply_receipt 已支持 result=3 拒绝等非成功结果状态机。CLI 之前只打印错误并关闭。

## Goals / Non-Goals
**Goals:** 拒绝/过期映射到协议结果码；无正文日志；发送 Receipt；客户端持久化 Rejected；错误 target 端到端测试。
**Non-Goals:** 为所有内部存储错误发明结果码；过期/时钟/配额各自单独端到端测试；代理代存 result=5；重试策略变化；配对/双机验收。

## Decisions
1. 按参考等级3语义：拒绝 result=3、过期 result=4；仅当 message_id 为16字节且非全零时回执；endpoint_id 使用本节点 endpoint。
2. 回执不写入 messages/deliveries（拒绝未入库）；打印固定元数据行不含内容/target。
3. 回执发送后关闭当前连接；客户端 apply_receipt 将 outbound 标为 Rejected，CLI send 因非 Delivered 返回1。
