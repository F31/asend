# M0.4fe 设备接力连接失败本地自动重试一次（D4.2b2b2a）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.2b2b2a（D4.2b2b2b 真实跨机/弱网/断电/平台验收保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅连接失败的本地一次自动重试；超时不自动重试；不声称真实弱网/跨机验收。**

## 变更

- `crates/asend-desktop/src/main.rs` `relay_send`：
  - 第一次 `timeout(5s, send_envelope(...))` 若结果为 `NodeSendError::Connect`，`tokio::time::sleep(250ms)` 后用同一 `envelope`（同一 `message_id`/`created_ms`）、同一 `message_id` 存储记录与同一 target 重试一次。
  - 超时 (`Err(Elapsed)`)、发送失败、回执失败、存储失败不自动重试；仍按原逻辑记失败。
  - 两次连接尝试都失败仍记 `CONNECT_FAILED` 并返回 409 `RELAY_FAILED`。
- `crates/asend-desktop/tests/snapshot.rs` 双桌面接力测试新增：
  - B 停止后先断言离线发送 409 `RELAY_FAILED`/`CONNECT_FAILED`（会经历一次内部重试但仍失败）。
  - 启动线程延迟 50ms 在原 `addr_b` 重启 B；随后 A 以 `relay-autoretry` 发送 relay；断言 B 重启 200、A 发送 200，且 B `/api/v1/relay` 含 `text=relay-autoretry-ok`、`state=pending_confirmation` 记录。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo test -p asend-desktop --locked` | 0 | 8 passed（约 12.2s，含延迟重启与两次失败路径） |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 仅连接错误重试一次、固定 250ms 延迟；无指数退避/多次尝试/抖动；超时不重试（避免 2×5s 挂起），真实弱网超时后无自动恢复。
- 重试复用首次 `created_ms` 与 `message_id`，超过 60s TTL 的重试会过期失败。
- 仅接力发送路径自动重试；普通消息发送、群发未自动重试。
- 未覆盖“第一次超时但实际已投递、重试去重”路径；未做真实跨机/弱网/断电/平台验收（D4.2b2b2b）。
- D3.1c、D3.8、D4.3b2b、D4.4b2b2b2、D5.2b2b、D5.4 仍未完成。

## 回退

还原 `crates/asend-desktop/{src/main.rs,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.2b2b2a/b 与 `WORK.md`；删除本证据。
