# M0.4z 源变化检测与取消

- 日期：2026-12-22
- 范围：发送/恢复在提交前复核源摘要，内容或大小变化时取消旧任务并报 SOURCE_CHANGED
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**文件身份/inode 变化检测、自动重新邀请、CHECK 异步 60s、COMMITTING 本地阶段保护、D 背压/公平、2 MiB 清单全局预算、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/files.rs`：新增 `FileError::SourceChanged`，Display `SOURCE_CHANGED`。
- `crates/asend-core/src/transfer/common.rs`：`source_final_digest` 的大小变化改返回 `SourceChanged`。
- `crates/asend-core/src/transfer/send.rs`：发送/恢复在 D OPEN 后固定摘要；DATA_READY 后复核，内容/大小变化时发送 CANCEL（发送失败忽略）并返回 SourceChanged；初始摘要若已源变化同样取消。
- `crates/asend-core/tests/m0_4_file_timeouts.rs`：新增 `source_changed_after_ready_cancels_and_errors`（先红灯），假接收端在 DATA_READY 前改写同长度源文件，断言发送收到 CANCEL 并返回 SourceChanged。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 88 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 38 passed, 0 failed |

## 未测项与已知限制

- 仅以文件大小 + 内容摘要判断，不检测文件身份/inode/路径指向变化；同为大小和摘要一致的不同文件不触发。
- 源变化后仅发送一次 CANCEL，不等待/验证接收端取消结果，不自动重新邀请。
- 块发送中途源变化可能导致接收端先报块哈希错并暂停，未必到达 READY 复核阶段；本卡覆盖 READY 前后摘要复核。
- 未做 CHECK 异步 60s、COMMITTING 本地阶段保护、D 背压槽位/多任务公平、2 MiB 全局清单预算。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 files/common/send 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
