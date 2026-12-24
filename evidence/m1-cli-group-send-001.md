# M0.4cz CLI 固定群发送

- 日期：2026-12-22
- 范围：`m1-cli-group-send`（推进 `m1-node-runtime` 2.2b2b 群命令）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + 环回 TLS/SQLite
- 边界：**仅单次固定群文本分发与计数；未实现群保存/加载/撤权命令、多成员真实网络、文件、桌面 UI、双机；真实环境 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：新增 `send-group` 参数解析（`--data-dir/--domain/--peer/--conversation-id/--member` 可重复/`--text`；member `DOMAIN:PEER:ENDPOINT:ADDR:KEY` 支持地址内冒号；缺参/非法退出2）；构造 FixedGroup（发送者+成员）、GroupEndpointKeys、地址映射、成员 pending 绑定；BusinessConfig 启用 `envelope/durable_receipt/group_v1`；模板 `group_epoch=Some(1)`、required 含 group_v1、delivery=3；调用 `dispatch_fixed_group_scheduled`，输出 `sent-group delivered=N offline=N failed=N`，failed 非空退出1；node 接受模式 BusinessConfig 同时启用 group_v1。
- `crates/asend-cli/tests/node.rs`：新增单成员群发送端到端测试（退出0/delivered=1/offline=0/failed=0，节点 accepted 与 envelope duplicate=false count=1 receipt=true）与缺参退出2测试（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 166 通过（新增 2 CLI 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 118 passed, 0 failed |

- `m1-cli-group-send` 已归档并更新主 specs。

## 未测项/限制

- 仅单成员环回端到端；多成员并发、部分离线/部分失败、配额/端点键缺失/重复成员等 CLI 行为未单独测试（核心 group 测试已有覆盖）。
- 群消息仅使用节点既有 Envelope 接收/回执；未做群成员保存/加载/撤权管理、接收展示、文件、配对窗口/UI。
- node 启用 group_v1 后未重跑真实双机/平台；真实环境、断电、Windows/NFC/K06、独立实现、ND01/02/41 与 M0 复核 NOT_RUN。

## 回退

- 还原 `crates/asend-cli/src/main.rs`、`crates/asend-cli/tests/node.rs`，删除 `m1-cli-group-send` 归档/证据并还原 `m1-node-runtime/tasks.md` 2.2b2b 与 `WORK.md`。
