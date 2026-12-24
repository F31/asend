## Context
MANIFEST 页解码为 WireEntry 并累积；预算按页编码帧长度计，全局共享 LoadControl。

## Goals / Non-Goals
**Goals:** 共享 2 MiB 预算；超额 REJECT/错误且不落库；成功/错误均释放预算。
**Non-Goals:** 64 MiB 流式清单索引、默认入口强制挂接 LoadControl、CREDIT/暂停重入轮、正式基准/双机。

## Decisions
1. 每页用 message_frame_len 计算长度，load.budget.reserve_manifest(page_len) 获取 guard 存入 Vec<BudgetGuard>。
2. 拒绝时发送 Reject code MANIFEST_BUDGET 并返回 FileError::Load(error)；create_offer/accept 后 drop guards，错误路径自动释放。
