# M0.4ba COMMITTING 本地阶段超时保护

- 日期：2026-12-22
- 范围：COMMITTING INTENT/PUBLISHED 阶段超时、状态处理与接收端 STATE
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**无法中断正在进行的本地 rename/fsync；后台读盘任务真正取消、真实断电注入、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/files.rs`：transfers 增加 commit_started_ms；新增 commit_prepare_at/publish_rename_at/commit_finish_at；超时返回 CommitTimeout；INTENT 超时 publish 转 Failed；PUBLISHED 超时 finish 保持 Committing；旧 API 使用当前时间+60s 包装。
- `crates/asend-core/src/transfer/common.rs`：TransferTimeouts 增加 committing（默认 60s）。
- `crates/asend-core/src/transfer/receive.rs`：提交链路使用 _at + timeouts.committing，失败发送 STATE reason。
- `crates/asend-core/tests/m0_3_files.rs`：新增 `committing_timeout_fails_intent_and_keeps_published_recoverable`（先红灯）；更新超时字面量测试。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 111 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 64 passed, 0 failed |

## 未测项与已知限制

- 本地 publish/commit 仍同步执行；超时只能在操作前后检查，无法中断已进行的 rename/fsync。
- PUBLISHED 超时仅返回 CommitTimeout 不改变状态，需调用方通过 recover/finish 完成；未实现自动重试。
- 接收端网络级 COMMITTING 超时未单独测试（用默认/测试超时结构字面量回归）；STATE 发送分支未逐一模拟。
- 新增 commit_started_ms 列无旧库迁移。
- 后台读盘任务真正取消、真实断电注入未实现。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 files/common/receive 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
