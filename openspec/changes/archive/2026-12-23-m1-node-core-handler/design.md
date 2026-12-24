## Context
CLI 已实现 Ping/Envelope/拒绝/回执语义，但逻辑位于二进制 main；桌面端无法复用。迁移到核心库保持协议/存储规则单一来源。

## Goals / Non-Goals
**Goals:** 核心同步处理单条已解码消息，返回可观测事件；回执与拒绝规则不变；CLI 仅编排日志/连接/停机；既有全量测试保持通过。
**Non-Goals:** 连接接受/身份配置/配对/文件群组/桌面 UI/指标；不为未知消息发明处理语义。

## Decisions
1. handle_message 接收 &mut BusinessConnection、&MessageStore、本地/来源 Subject 与本地 endpoint、now_ms；不在核心做日志或进程退出。
2. Pong/Ping 只返回事件（Pong 已由读层自动写回）；Envelope/拒绝与 CLI 原逻辑一致；其他消息返回 Unsupported 由调用方决定断开。
3. 连接发送失败映射 NodeSessionError::Connection，内部存储错误映射 Envelope；无敏感内容输出。
