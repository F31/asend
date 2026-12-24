## Why

P08 要求 RESUME 并发不同请求返回 BUSY；同一 resume_id 同一参数且原票据仍有效未消费时重放原区间与 ACCEPT，不新增代次。当前实现每次 RESUME 都递增代次，且在等待新 D 时不处理重放的 RESUME。

## What Changes

- FileManager 新增 `resume_at`：`Recover` 状态拒绝并发 RESUME 返回 `Busy`；持久保存每次恢复的原区间与 epoch，同 `resume_id` 仅在状态 Armed、票据未消费且未过期时重放原区间，不递增代次、不重签票据。
- 接收循环等待 D 时处理 RESUME 重放，重发 RESUME_STATE 与原 ACCEPT；暂停态新 RESUME 仍执行 accept_resume 并递增 epoch。
- 新增 FileManager 与网络级测试，覆盖 BUSY、重放、票据消费/过期/换 ID 拒绝及重放后继续传入完成。

## Capabilities
### New Capabilities
- `m0-4-resume-replay`: 并发 RESUME 防护与同 ID 重放。

## Impact
- 修改 `files.rs`、`transfer/receive.rs`、`transfer/common.rs`；扩展 `tests/m0_3_files.rs`、`tests/m0_3_transfer_control.rs`；更新 WORK/OpenSpec。
