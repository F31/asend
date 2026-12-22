## Why

M0.3 要求目录清单、块、完成屏障、提交及恢复（接收中断、改名前后崩溃、丢失 SAVED 均能对账）。需先固化本地核心状态机与文件/SQLite 事务，再接入 Frame 20～34 与 D 通道。

## What Changes

- 新增 `files`：清单与 BLAKE3 摘要校验、块写入/重复/冲突/哈希错误、完成屏障、提交意图/原子改名/SAVED、恢复与代次检查点。
- 新增 `blake3` 依赖（ADR-004）。
- 明确残留：Frame 20～34 与 `asend-data/1` 网络接入、票据/超时/取消矩阵不在本卡。

## Capabilities

### New Capabilities
- `m0-3-files-core`: 文件清单、块、完成屏障、提交与恢复核心。

## Impact

- 新增 `crates/asend-core/src/files.rs`、`tests/m0_3_files.rs`、`docs/adr/ADR-004-m03-blake3.md`；修改 `lib.rs`、`Cargo.toml`/`Cargo.lock`、`WORK.md`。
- 双机/断电/Windows/D 通道网络接入保持 NOT_RUN。
