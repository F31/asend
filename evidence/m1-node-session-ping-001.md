# M0.4ch 无头 node 会话 Ping 与并发连接

- 日期：2026-12-22
- 范围：`m1-node-session-ping`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + 环回 TLS 双会话测试
- 边界：**仅 Ping/Pong 会话路径；未实现 Envelope/文件/群组业务、去重/持久化、连接上限/背压/指标/优雅排空/配对流程；双机与平台验收 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：接受循环用 `JoinSet` 管理每连接任务并继续 accept；成功后 spawn `serve_connection`；select 回收完成任务；关机信号后 `abort_all` 并等待任务清空再保存绑定。`serve_connection` 设 30s 读超时：Ping 打印 `asend-node ping nonce=N`（Pong 由 `BusinessReadHalf` 读层自动写回）、Pong 忽略、其他消息打印 unsupported 并结束、连接关闭安静结束、其他错误打印 connection failed。
- `crates/asend-cli/tests/node.rs`：端到端测试扩展：首连接保持时发送 Ping 42 并断言节点输出与 Pong 42；同时接入第二客户端发送 Ping 43 并断言并发接受与 Pong 43；之后维持绑定持久化重启验证（先红灯测试因连接被立即丢弃而挂起，超时后清理进程重跑）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 158 通过（端到端测试扩展，无新增计数） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 105 passed, 0 failed |

## 未测项与已知限制

- 非 Ping/Pong 业务消息当前打印 unsupported 并关闭连接；无 Envelope 持久化/去重、文件/群组命令。
- 无连接数上限/拒绝指标/背压/优雅排空/重连；关机直接 abort 连接任务。
- 仅环回单机双会话；未做双机真实网络、断开重连、断电、Windows/NFC/K06、独立实现、M0 复核（NOT_RUN）。
- 回退：还原 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
