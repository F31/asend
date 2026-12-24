# m1-node-runtime TLS 优雅关闭与空闲监听超时修正（2.4b1b）

- 日期：2026-12-24
- 范围：`m1-node-runtime` 2.4b1b（真实双机复验后的关闭/日志修正）
- 环境：WSL Linux x64 `10.0.0.184` ↔ Windows 11 x64 `10.0.0.142`

## 变更

- `crates/asend-core/src/business.rs`：`BusinessWriteHalf::shutdown()` / `BusinessConnection::shutdown()` 对写半部调用 `AsyncWriteExt::shutdown()`，完成 TLS `close_notify`。
- `crates/asend-core/src/node.rs`：`send_envelope` 在等级 1 完成本地写入后、等级 2/3 应用回执后，以 1s 超时调用 `connection.shutdown()`（忽略关闭错误，不影响投递结果）。
- `crates/asend-core/tests/business_session.rs`：新增 `graceful_shutdown_sends_tls_close_notify`，验证客户端 shutdown 后服务端 `receive` 返回普通 `connection closed`，错误中不含 `close_notify`。
- `crates/asend-cli/src/main.rs`、`crates/asend-desktop/src/main.rs`：运行时 accept 循环把空闲监听产生的 `BusinessError::HandshakeTimeout` 视为正常继续（CLI 不再打印 `accept failed`，桌面不再更新 `last_error`）。
- 重新交叉编译 Windows x64 `asend-cli.exe`、`asend-desktop.exe`。

## 验证

| 检查 | 结果 |
|---|---|
| `cargo test -p asend-core --test business_session --locked graceful_shutdown` | 1 passed |
| `cargo test --workspace --locked` | **184 passed** |
| `cargo fmt --all -- --check` / `cargo check` / `cargo clippy -D warnings` | 通过 |
| `openspec validate --all --strict --no-interactive` | 126 passed, 0 failed |
| 本机 CLI node 空闲监听 11s | `asend-node ready ...` 后正常停止，日志中 `accept failed` 数量为 0 |
| 真实双机第二条消息（修正后 exe） | 本机 `result=2 state=delivered`；Windows `accepted peer=...`、`envelope duplicate=false count=2 receipt=true`，无 `without TLS close_notify` 警告 |

注：真实双机复验时笔记本运行的仍是上一版 exe（仅有 TLS shutdown 修正，尚无空闲监听过滤），因此日志仍出现周期性 `accept failed: handshake step timed out`；最新 Windows exe 已包含过滤修复，但尚未由用户在笔记本上再次覆盖复验。

## 未测项/限制

- 桌面运行时空闲监听过滤未在真实桌面 `serve` 上单独等待 10s 验证；本机验证的是 CLI node 路径。
- 仅验证单向本机→Windows 投递；反向、群发、接力、文件跨机和真实弱网/断电仍 NOT_RUN。
- 未覆盖 shutdown 超时/对端不读 close_notify 时的资源回收专项；仅 1s 超时忽略错误。
- ND01/ND02/ND41 完整真实双机/断电/Windows/独立实现回归仍未完成，不将本基础复验计入完整验收。

## 回退

还原 `crates/asend-core/{src/business.rs,src/node.rs,tests/business_session.rs}`、`crates/asend-cli/src/main.rs`、`crates/asend-desktop/src/main.rs`、`openspec/changes/m1-node-runtime/tasks.md` 2.4b1b、`WORK.md` 与真实双机证据复验段，删除本证据。
