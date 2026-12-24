# M0.4bk 人工确认 300s

- 日期：2026-12-22
- 范围：backlog 2.2b2b2b2a，文件邀请人工确认 300s 窗口
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**无真实 UI；原 C 身份严格绑定（2.2b2b2b2b）未做；正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/files.rs`：新增异步 `ManifestConfirmation` trait（返回 boxed future）与 `FileError::ConfirmTimeout`。
- `crates/asend-core/src/transfer/common.rs`：`TransferTimeouts` 增 `confirm`，默认 300s。
- `crates/asend-core/src/transfer/send.rs`：发送端等待初始 ACCEPT 改用 `timeouts.confirm`。
- `crates/asend-core/src/transfer/receive.rs`：清单/摘要/策略校验后等待确认；select 确认 future、confirm 定时器与控制面：STATUS 回 LIST，拒绝回 REJECT(code)，超时回 REJECT(CONFIRM_TIMEOUT) 并返回 ConfirmTimeout，控制断开/CANCEL/异常丢弃邀请且不落库；确认 Ok 后才 create_offer/accept 并发 ACCEPT。旧入口传 None 自动接受。
- `crates/asend-core/src/transfer.rs`：新增 direct/scheduled `receive_file_transfer*_with_confirmation` 入口。
- `crates/asend-core/tests/m0_4_file_timeouts.rs`：新增允许、拒绝、80ms 超时与等待确认期间控制断开 4 个测试；时间结构补 confirm 字段。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过（最终复跑在 clippy 修复后） |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 126 通过（新增 4 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过（修正测试 default 字段赋值） |
| `openspec validate --all --strict --no-interactive` | 0 | 74 passed, 0 failed |

## 未测项与已知限制

- 无真实用户界面/系统通知；确认回调由调用方提供，未做跨重启待确认邀请持久化。
- 等待确认期间收到 CANCEL/非 STATUS 控制消息按 InvalidState 丢弃邀请，未持久化 LIST 状态与 CANCELLED 结果。
- 原 C 身份严格绑定未实现；恢复重放仍只按任务/票据状态判定。
- 正式基准、双机、断电、Windows/NFC/K06、M0 复核 NOT_RUN。
- 回退：还原 `files.rs`、`transfer/common.rs`、`transfer/send.rs`、`transfer/receive.rs`、`transfer.rs` 与测试，删除本变更/证据并还原 `WORK.md` 与 backlog 勾选。
