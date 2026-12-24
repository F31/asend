## Context
核心 node 模块已承载会话处理；发送编排需要同样复用，避免桌面端重写等级/回执状态机。

## Goals / Non-Goals
**Goals:** 核心单次发送 API；SendContext 携带连接/存储/身份参数；等级1本地写、等级2/3接收并应用Receipt；错误分类；CLI行为与错误文案保持。
**Non-Goals:** 重试/延迟/outbound prepare/参数解析/日志；文件群组/配对/桌面UI；在线撤销热更新。

## Decisions
1. send_envelope 只做单次尝试；重试循环仍由调用方（CLI）负责，保持 outbound 与 attempt 计数在外层。
2. 等级由 envelope.delivery 决定；等级1调用 complete_local_write，其他等待同 message_id Receipt 后 apply_receipt。
3. 错误分为 Connect/Send/Receipt/Store；receipt endpoint 必须32字节；CLI 映射为原有 stderr 文案以保持现有测试与运维习惯。
