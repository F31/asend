## Context
核心 connect_business/Envelope/Receipt 与节点接收存储已存在；本卡只做单条文本消息发送，不引入 outbound 队列。

## Goals / Non-Goals
**Goals:** 完整参数解析与错误退出；身份目录复用；单服务端绑定；connect/发送/回执校验；不输出正文；CLI 端到端测试与缺参测试。
**Non-Goals:** outbound SQLite 队列/重试/离线发送/Receipt 应用、文件/群组消息、多收件人、--to 自动补全、内容加密/口令、配对流程、双机验收。

## Decisions
1. --trust 仅允许一个服务端绑定，用其 domain/peer/endpoint 注册 pending 绑定并 pin 服务端证书。
2. message_id/conversation_id 由当前时间纳秒/进程ID/tag 混成16字节非零值；非密码学令牌，仅作去重标识。
3. delivery=3 请求 durable receipt；收到后校验 message_id 一致并打印公共元数据；正文不落日志。
