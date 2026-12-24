# M0.4ff 普通消息发送连接失败本地自动重试一次（D4.1c）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.1c
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅连接失败的本地一次自动重试；超时不自动重试；不声称真实弱网/跨机验收。**

## 变更

- `crates/asend-desktop/src/main.rs` `send_message`：
  - 第一次 `timeout(5s, send_envelope(...))` 若为 `NodeSendError::Connect`，等待 250ms 后用同一 `envelope`（同一 `message_id`/`created_ms`）重试一次。
  - 超时、发送/回执/存储失败不自动重试；最终仍映射 409 `SEND_FAILED`（超时为 `SEND_TIMEOUT`）。
- `crates/asend-desktop/tests/snapshot.rs` 双桌面发送测试在接力自动重试后新增：停止 B → 线程延迟 50ms 原端口重启 B → A 以 `send-autoretry` 发送普通消息 → 断言 A 返回 200（自动重试成功）且 B 重启成功。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo test -p asend-desktop --locked` | 0 | 8 passed（约 12.7s） |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 仅连接错误重试一次、固定 250ms；无指数退避/多次尝试/抖动；超时不自动重试。
- 仅普通消息与接力发送具备该重试；群发、配对、运行时控制路径未统一处理。
- 重试复用首次 `message_id`/`created_ms`，超过 60s TTL 后重试会过期失败；未覆盖“超时但实际已投递、重试去重”路径。
- 未做真实跨机/弱网/断电/平台验收；D3.1c、D3.8、D4.3b2b、D4.4b2b2b2、D5.2b2b、D5.4 仍未完成。

## 回退

还原 `crates/asend-desktop/{src/main.rs,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.1c 与 `WORK.md`；删除本证据。
