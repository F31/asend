# M0.4cy 共用核心发送 Envelope 与回执应用

- 日期：2026-12-22
- 范围：`m1-node-core-send`（推进 `m1-node-runtime` 2.2b2b 共用接口）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；既有 CLI 集成测试回归
- 边界：**仅抽取单次发送编排到核心；重试仍由 CLI 负责；文件/群组命令、桌面 UI、真实双机与真实环境验收 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/node.rs`：新增 `SendContext`、`SendOutcome`、`NodeSendError` 与 `send_envelope`：连接/发送 Envelope；等级1调用 `complete_local_write`；等级2/3 等待同 message_id Receipt 并 `apply_receipt`；错误分类 Connect/Send/Receipt/Store；校验 Receipt endpoint 为 32 字节。
- `crates/asend-cli/src/main.rs`：`run_send` 改为调用核心 `send_envelope`，保留参数解析、outbound prepare、绑定注册、有限重试/attempt 日志、状态校验与输出；错误文案保持既有格式；移除未使用的旧导入。
- `openspec/changes/m1-node-core-send` 已归档并更新主 specs。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 164 通过（全部 CLI send 集成路径回归） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过（清理两处未使用导入后） |
| `openspec validate --all --strict --no-interactive` | 0 | 117 passed, 0 failed |

## 未测项/限制

- 核心 `send_envelope` 错误变体未单独单测（由 CLI 集成测试覆盖主要成功/失败路径）；无单独核心发送单元测试。
- 未实现重试/退避/队列到核心（仍在 CLI）；未重测等级1更弱/强证据边界。
- 未实现文件/群组命令、桌面 UI、真实双机/断电/Windows/NFC/K06/独立实现/ND 证据（NOT_RUN）。

## 回退

- 还原 `crates/asend-core/src/node.rs` 与 `crates/asend-cli/src/main.rs`，删除本变更归档/证据并还原 `m1-node-runtime/tasks.md` 2.2b2b 与 `WORK.md`。
