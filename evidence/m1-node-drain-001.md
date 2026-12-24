# M0.4cm 无头 node 停机会话排空

- 日期：2026-12-22
- 范围：`m1-node-drain`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + 环回 TLS 会话测试
- 边界：**仅通知会话退出并限时等待任务；未完成未处理事务/最后回执、关闭协议握手、背压/指标；配对流程与双机平台验收 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：接受模式创建 watch 停机信号；`serve_connection` 通过 select 同时监听 `shutdown.changed()` 与 `receive()`，收到停机即结束并关闭连接；主循环收到 OS 信号后广播停机、打印 `asend-node draining connections`，在 `shutdown_timeout` 内等待 JoinSet 排空，超时 `abort_all` 并清空；之后保存绑定并保持 stopped 输出与退出码。
- `crates/asend-cli/tests/node.rs`：端到端测试扩展：重启节点保持已连接客户端时发送 SIGTERM，断言输出含 draining connections、客户端 `receive()` 返回错误（连接关闭），随后退出 143 并输出 stopped（先红灯缺 draining 输出）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 160 通过（端到端扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 110 passed, 0 failed |

## 未测项与已知限制

- 停机时不处理会话内未完成消息/文件事务、不发送最后回执/关闭帧，直接 drop TLS 连接；仅在 join 完成后保存绑定。
- 排空超时分支（abort_all）未单独构造慢连接任务测试；正常环回连接路径已验证。
- 无连接数限制/背压/排空指标；无配对流程与文件/群组业务。
- 真实双机/网络故障/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
