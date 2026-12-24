# M0.4cl 发送端 outbound 持久化与回执应用

- 日期：2026-12-22
- 范围：`m1-send-outbound-store`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + SQLite + 环回 TLS
- 边界：**仅在线单次发送的持久化与回执应用；未实现自动重试/队列扫描/Unknown 超时/取消/多收件人/群组/配对流程；双机与平台验收 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：`send` 新增可选 `--message-id HEX`、`--conversation-id HEX`（16字节hex）；连接前打开 `data-dir/messages.db` 并 `prepare_outbound` 落 Queued（失败 `store failed` 退出1）；连接失败保留 Queued；收到同 message_id Receipt 后 `apply_receipt` 并要求状态 Delivered；成功输出追加 `state=delivered`。usage 更新。
- `crates/asend-cli/tests/node.rs`：成功发送测试解析 message_id 并查询客户端 MessageStore 断言 Delivered/receipt_result=2；新增连接失败测试（固定 message-id/conversation-id 指向已关闭端口）断言退出1、stderr connect failed 且 outbound 状态 Queued（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 160 通过（新增 1 CLI 连接失败测试；端到端扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 109 passed, 0 failed |

## 未测项与已知限制

- 无自动后台重试/队列扫描/Unknown 超时/取消；固定 ID 参数只用于单次发送或外部重启重试，本卡未实现重试循环。
- 连接失败保留 Queued 后无 `--retry` 入口；重试需再次调用 send 且固定相同 message/conversation id（未在本卡测试重复固定 ID 重试路径）。
- 仅单收件人/delivery=3/text/组；无多收件人/群组/文件/配对流程。
- 真实双机/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
