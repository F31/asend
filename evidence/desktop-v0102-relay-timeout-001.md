# M0.4fb 设备接力发送本地超时失败切片（D4.2b2b1）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.2b2b1（D4.2b2b2 自动重试/真实跨机/弱网/断电/平台验收保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅桌面接力发送的本地超时保护与失败记录；不声称真实跨机/弱网验收，不自动重试。**

## 变更

- `crates/asend-desktop/src/main.rs` `relay_send`：用 `tokio::time::timeout(Duration::from_secs(5), send_envelope(...))` 包裹发送；结果改为 `Ok(Ok(outcome))` 成功、`Ok(Err(NodeSendError))` 原失败原因、`Err(_)` 映射为 `("failed", Some("TIMEOUT"))`；仍返回 409 `RELAY_FAILED` 并原子写 `desktop-relay.json`。
- 失败分支不写入 `operations[operation_id]`，因此超时/失败不消费操作键，可用同一 `operation_id` 重试。
- 重试修复：同一操作键的确定性 `message_id` 首次失败后，记录已有 `created_ms`；重试复用该 `created_ms`（避免 `prepare_outbound` 因 canonical 中时间戳不同报 `ID_CONFLICT: same key with different content`），允许用同一操作键与原消息 ID 重新投递。
- `crates/asend-desktop/tests/snapshot.rs`：双桌面回环测试新增静默 TCP 监听（accept 后只读直到客户端关闭，不返回 TLS/回执），`POST /api/v1/relay/send` 约 5s 后返回 409 `RELAY_FAILED`，`/api/v1/relay` 中存在 `text=relay-timeout-fail`、`state=failed`、`failed_reason=TIMEOUT` 的 outgoing 记录；随后 join 监听线程，再以同一 `operation_id`/正文改投在线 B，断言返回 200 且 B 收到 `text=relay-timeout-fail` 的 `pending_confirmation` 记录。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo test -p asend-desktop --locked` | 0 | 8 passed（含新增超时测试，约 6.3s） |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 仅接力发送路径加 5s 总超时；普通消息发送、群发、配对、运行时控制路径未加同一超时，仍可能在异常对端上等待。
- 没有自动重试/退避/多次尝试；失败后需调用方用原操作键显式重发；未做超时后的半开连接/资源回收专项验证。
- 5s 固定阈值未配置化，未在真实弱网/跨机/高延迟/断电场景校准；仅本地静默 TCP 监听模拟。
- 重试超过原 TTL（60s）会按过期失败，未做“重试换新消息 ID/新操作键”的用户向导；重试复用首次 created_ms，未在真实跨机/弱网场景验证。未实现自动重试/真实跨机/弱网/断电/平台验收（D4.2b2b2）。
- 未实现文件/托管/治理真实双机、二维码/相机、任务栏/平台剪贴板/屏幕阅读器/高 DPI/浏览器验收。

## 回退

还原 `crates/asend-desktop/{src/main.rs,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D4.2b2b1/b2 与 `WORK.md`；删除本证据。
