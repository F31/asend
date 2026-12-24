# M0.4bb 后台 CHECK 读盘协作取消

- 日期：2026-12-22
- 范围：CHECK 后台摘要任务通过 AtomicBool 在块间协作取消，超时/CANCEL 置位
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**单次 read 系统调用无法中断；COMMITTING rename/fsync 取消、真实断电、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/hashing.rs`：新增 `blake3_file_cancellable(path, &AtomicBool)`，每 64KiB 块及最终化前检查；`blake3_file` 使用永久 false 包装。
- `crates/asend-core/src/files.rs`：新增 `FileError::CheckCancelled` 与 `staged_final_digest_cancellable`；普通 `staged_final_digest` 兼容包装。
- `crates/asend-core/src/transfer/receive.rs`：CHECK 后台任务持有取消标志；超时/CANCEL 置位 `Arc<AtomicBool>`，结果丢弃。
- `crates/asend-core/tests/m0_3_files.rs`：新增 `cancellable_file_hash_stops_on_flag`（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 112 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 65 passed, 0 failed |

## 未测项与已知限制

- 取消粒度为一个 64KiB 块读取；正在进行中的单次 read 系统调用无法中断。
- 仅哈希读循环协作取消；后期文件摘要/空文件路径不额外检查（空文件开销可忽略）。
- 网络级超时/CANCEL 置位后的后台退出时序未单独测试；FileManager 哈希取消与全量回归覆盖。
- COMMITTING 本地 rename/fsync 无法取消。
- 真实断电/双机/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 hashing/files/receive 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
