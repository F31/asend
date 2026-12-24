# M0.4fg 群消息发送本地超时与原键重试（D4.3b1b）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.3b1b
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**本地群发超时与原键显式重试；不声称自动重试/真实双向网络/弱网验收。**

## 变更

- `crates/asend-desktop/src/main.rs` `send_group`：
  - `dispatch_fixed_group_scheduled` 包裹 `tokio::time::timeout(5s)`；超时返回 409 `GROUP_FAILED`，消息 `GROUP_TIMEOUT`，不写 `desktop-group.json` 操作记录。
  - 打开 `MessageStore` 提前；`created_ms` 通过遍历成员调用 `delivery_created_ms(sender, member_subject, member_endpoint, message_id)`，若已有首轮投递行则复用其 `created_ms`，否则 `now_ms()`；同 `operation_id` 重试避免 `prepare_group_outbound` 的 `ID_CONFLICT`。
- `crates/asend-desktop/tests/snapshot.rs` 群发测试新增：静默 TCP 监听作为 B 成员地址 → 5s 后 409 `GROUP_FAILED/GROUP_TIMEOUT`；join 监听后用同一 `operation_id`/会话/正文与在线 `addr_b` 重试 → 200 `delivered=1`；150ms 后 B `/api/v1/snapshot` 含该群 `message_id`。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo test -p asend-desktop --locked` | 0 | 8 passed（约 17.8s） |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 仅整体 5s 超时；多成员（最多 32）/高延迟场景下 5s 可能过短且未配置化；未按成员分别超时/取消在途连接专项验证。
- 超时可能发生在部分成员投递后；未专项验证“部分已投递 + 重试去重/重复回执/结果计数”语义，仅单成员超时后重试成功路径。
- 不做自动重试/退避；重试复用首次 `created_ms`，超过 60s TTL 会过期失败；失败不写操作记录故同一 `operation_id` 可重试，但请求哈希不含成员地址（改投在线地址允许）。
- 群发 UI 无超时提示专门文案，仅显示后端错误；真实跨机/弱网/断电/平台验收仍 NOT_RUN（D4.3b2b/D5.4）。

## 回退

还原 `crates/asend-desktop/{src/main.rs,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.3b1b 与 `WORK.md`；删除本证据。
