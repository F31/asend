## Context
所有现有接收入口传 None；拒绝在 create_offer 前发生，避免落库；策略同步、无状态更易测试与复用。

## Goals / Non-Goals
**Goals:** 小 trait 注入策略；拒绝发送 code 并返回 Rejected；现有入口兼容。
**Non-Goals:** 异步策略/用户交互 UI、人工确认 300s、CHECK 异步 60s、COMMITTING 阶段保护、正式基准/双机。

## Decisions
1. `ManifestPolicy: Send + Sync` 方法返回 `Result<(), &'static str>`；`AcceptAll` 默认。
2. 接收内部 `policy: Option<&dyn ManifestPolicy>`；拒绝时发 `REJECT {transfer_id, code}` 后返回 `FileError::Rejected(code)`；REJECT 发送失败返回发送错误。
