# M0.4co 无头 node Envelope 拒绝回执

- 日期：2026-12-22
- 范围：`m1-node-envelope-reject`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + SQLite + 环回 TLS 测试
- 边界：**仅实现可识别校验失败的 Receipt 结果码回执；未分别端到端测试过期(4)/时钟/配额，未实现 result=5 代理代存/重试策略调整/配对流程；双机与平台验收 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：`serve_connection` 的 Envelope 存储/校验错误分支映射：`Expired` → result=4/kind=expired；`BadFrame/InvalidTarget/IdConflict/ImmutableTargetViolation/QuotaExceeded/ClockUntrusted` → result=3/kind=rejected；message_id 为16字节非零时发送 `Receipt(message_id, result, endpoint_id=本地 endpoint)`（不落库），打印不含正文的 `asend-node envelope rejected kind=<kind> result=<n>`，随后关闭当前连接；其他内部错误仍打印关闭。
- `crates/asend-cli/tests/node.rs`：端到端测试扩展：CLI send 故意发送错误 target，断言退出1、stderr 含 `state Rejected`，节点输出 accepted 与 `envelope rejected kind=rejected result=3`，客户端对应的 outbound 持久状态为 Rejected（先红灯为连接被直接关闭）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 160 通过（端到端扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 112 passed, 0 failed |

## 未测项与已知限制

- 仅错误 target(result=3) 路径有端到端测试；Expired(4)/ClockUntrusted/QuotaExceeded/BadFrame/IdConflict 各错误分支未单独测试。
- 拒绝回执不写入收件库；回执后关闭连接，不继续接收同连接后续消息；发送端不自动降级/重试其他目标。
- 未实现 result=5 代理代存；未做配对流程、文件/群组消息。
- 真实双机/网络故障/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
