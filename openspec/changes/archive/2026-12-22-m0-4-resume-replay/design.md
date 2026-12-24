## Context
Transfer 暂停/恢复已有 epoch 与票据，但每次 RESUME 无条件递增 epoch；等待 D 时只处理 STATUS/CANCEL。

## Goals / Non-Goals
**Goals:** 并发 RESUME 返回 BUSY；同 resume_id 在 Armed、票据有效未消费时重放原区间/原票据/同 epoch；网络等待 D 时可处理重放。
**Non-Goals:** 严格绑定原 C 身份（当前网络入口单 C 串行，跨 C 重连恢复仍属后续）、人工确认 300s、恢复报告 30s、CHECK 异步 60s、正式基准/双机。

## Decisions
1. 新增 `FileManager::resume_at(..., now_ms)` 并在事务中完成重放查询、恢复记录写入与 transfers 更新；`resume` 使用当前时间调用它。
2. 新增 `transfer_resumes` 表保存 resume_id、原/新 epoch 与区间 JSON；重放要求 state=Armed、ticket_consumed=0、now<=expires，否则返回 InvalidState（控制面回 STATE）。
3. 接收循环等待 D 的 select 处理 RESUME：重放成功只重发 RESUME_STATE/ACCEPT，不调用 accept_resume。
