# M0.4fd 桌面消息发送本地超时与原键重试（D4.1b）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.1b
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**本地回环静默对端超时与显式原键重试；不声称自动重试/真实跨机/弱网验收。**

## 变更

- `crates/asend-core/src/storage.rs`：新增 `MessageStore::delivery_created_ms(sender, target, target_endpoint, message_id)`，按投递键查询既有 `created_ms`，不存在返回 `None`（只读，不加锁外 I/O）。
- `crates/asend-desktop/src/main.rs` `send_message`：
  - 打开 `MessageStore` 后先查 `delivery_created_ms`，重试同一 `operation_id` 时复用首次 `created_ms`，避免 `prepare_outbound` 因 canonical 时间戳不同报 `ID_CONFLICT`。
  - `send_envelope` 包裹 `tokio::time::timeout(5s)`；超时返回 409 `SEND_FAILED`，消息 `SEND_TIMEOUT`，不写 `desktop-send.json` 操作记录；其余错误仍映射 `SEND_FAILED`。
  - 操作记录仅在成功后写入，失败后可用同一 `operation_id` 重试。
- `crates/asend-desktop/tests/snapshot.rs` 双桌面发送测试新增：静默 TCP 监听（accept 后读到客户端关闭）→ `POST /api/v1/messages/send` 5s 后 409 `SEND_FAILED/SEND_TIMEOUT`；join 监听后以同一 `operation_id`/正文/target 改投在线 B → 200 `Delivered`；B `/api/v1/snapshot` 含该 `message_id` 且 `result=2`。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo test -p asend-desktop --locked` | 0 | 8 passed（含新增超时+重试断言，约 11.5s） |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 仅普通消息发送路径加 5s 超时；群发、配对、运行时控制路径未加同一超时，仍可能在异常对端上等待。
- 无自动重试/退避/多次尝试；需调用方显式用原操作键重发；未做超时后半开连接/后台任务资源回收专项验证。
- 5s 固定阈值未配置化，未在真实弱网/跨机/高延迟/断电场景校准；仅本地静默监听模拟。
- 重试复用首次 `created_ms`；超过原 TTL（60s）后重试可能过期失败，未做“换新操作键/新消息 ID”引导。
- D4.2b2b2 自动重试/真实跨机/弱网/断电/平台、D3.1c、D3.8、D4.3b2b、D4.4b2b2b2、D5.2b2b、D5.4 仍未完成。

## 回退

还原 `crates/asend-core/src/storage.rs`、`crates/asend-desktop/{src/main.rs,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.1b 与 `WORK.md`；删除本证据。
