## Context
接收端在构建/校验清单后直接 `?` 返回错误，控制连接随后被关闭。

## Goals / Non-Goals
**Goals:** 条数与摘要/总字节失败发送带原因的 REJECT，再返回原错误；不持久化任务。
**Non-Goals:** 完整可配置策略拒绝入口、人工拒绝 UI、CHECK 异步 60s、COMMITTING 本地阶段保护、正式基准/双机。

## Decisions
1. 条数不匹配：发送 `Reject {transfer_id, code:"INVALID_MANIFEST"}`；摘要/总字节不匹配：`code:"MANIFEST_MISMATCH"`；发送失败以发送错误返回。
2. 保留原错误类型，调用方仍可据此判断；REJECT 在 create_offer 前发送，无落库。
