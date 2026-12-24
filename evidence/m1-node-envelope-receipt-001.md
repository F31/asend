# M0.4ci 无头 node Envelope 持久化去重与回执

- 日期：2026-12-22
- 范围：`m1-node-envelope-receipt`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + SQLite + 环回 TLS 端到端
- 边界：**仅接收端 Envelope 落库/去重/Receipt；未实现 outbound 队列/重试/Receipt 应用、群组消息、容量限制/清理、失败指标、配对流程；双机与平台验收 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：接受模式打开 `data-dir/messages.db`（`Arc<MessageStore>`），失败 stderr `asend-node store failed` 退出 1；连接从已验证 peer Hello 取 origin `Subject`，本地 `Subject` 来自 `--domain/--peer`，本地 endpoint 为回执 endpoint；`serve_connection` 收 `Envelope` 调用 `receive_envelope(now_ms)`，仅打印 `asend-node envelope duplicate=<bool> count=<n> receipt=<bool>`（不记录正文），有回执则发送 `Receipt`；存储/校验错误打印 `envelope rejected` 并关闭连接；重复投递返回相同 Receipt。
- `crates/asend-cli/tests/node.rs`：端到端测试扩展：发送 delivery=3 Envelope，断言首次输出与 Receipt(result=2/endpoint=server)，重复发送输出 duplicate=true 且回执相同；断言 messages.db 存在；重启后重发同 Envelope 输出 duplicate=true count=1 且回执与首次相同（先红灯测试因无 Envelope 处理而挂起，超时清理进程后重跑）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 158 通过（端到端测试扩展，无新增计数） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 106 passed, 0 failed |

## 未测项与已知限制

- 无发送端 outbound 队列/重试、Receipt 应用到发送方、delivery=1/2 回执语义；只验证 delivery=3。
- 无群组消息、存储容量上限/清理/备份、失败/过期/重复计数指标；SQLite 持久化沿用既有 WAL/FULL。
- 无配对流程、动态信任/撤权；日志仅输出元数据，但测试未覆盖恶意超大/畸形帧的日志面。
- 真实双机/网络故障/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
