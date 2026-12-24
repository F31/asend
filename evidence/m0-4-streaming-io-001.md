# M0.4n 文件摘要与发送流式读取

- 日期：2026-12-22
- 范围：M0.4n（`hashing::blake3_file` 固定缓冲；发送端摘要/分块、接收端暂存摘要流式化；去除整文件 `fs::read`；附带修正 DataWriteHalf 完成写后 TLS flush）
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，基线 `ced306f`，本次改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**源文件发送期间并发修改检测、真实 RSS 测量、零拷贝/sendfile、正式 10 GB/10000/3 轮基准、双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- 新增 `crates/asend-core/src/hashing.rs` 并导出：`blake3_file(path)` 用 64 KiB 栈缓冲循环 `read`，返回 `(size, digest)`，缺失文件返回 `FileError::Io`。
- `crates/asend-core/src/transfer/common.rs`：`source_final_digest` 改用 `blake3_file` 流式摘要，仍校验源大小与清单一致（不一致返回 InvalidManifest）。
- `crates/asend-core/src/transfer/send.rs`：`send_source_range` 改用 `File::open` + metadata 大小校验 + `seek(start)` + 每块 `read_exact` 到块大小 Vec；每次仅持有一个块缓冲，不再整文件读入内存。
- `crates/asend-core/src/files.rs`：`compute_staged_final_digest` 改用 `blake3_file`；保留零字节文件缺失回退空摘要及大小不符/缺失映射 `MissingBlock` 的语义。
- `crates/asend-core/src/data.rs`：DataWriteHalf 写完成后执行带超时 `flush`；失败时保留 pending(offset=len)，避免 TLS 缓冲未推出导致尾帧丢失（M0.4n 测试发现）。
- 新增 `crates/asend-core/tests/m0_4_streaming.rs`；`m0_4_transfer_scheduled.rs` 文件内容增大到 150,000 字节、块 16,384 字节（多块且摘要跨多个 64 KiB 缓冲）。
- 更新 `WORK.md`、`m0-4-write-recovery-001.md` 补记与 OpenSpec。

## 过程说明

先新增 `m0_4_streaming` 测试并运行，退出 101（`asend_core::hashing` 不存在），确认红灯。实现后流式摘要测试通过；150,000 字节 scheduled 传输测试出现 10s 超时，调试发现接收端在 `receive_and_apply` 收到 TLS unexpected EOF：发送端写完块帧后未 flush 即 drop 数据连接，尾帧未推出。修复 DataWriteHalf 在帧字节完成时带超时 flush；再次运行全量通过。调试用临时日志已全部移除。

## 覆盖内容

- 流式摘要：200,000 字节文件（跨多个 64 KiB 缓冲）`blake3_file` 返回大小与摘要与 `blake3_32(全量)` 一致；空文件大小 0 且摘要与 `blake3_32(&[])` 一致；缺失文件返回 `Io`。
- 多块传输：150,000 字节文件（16,384 块，10 个块）经 scheduled 传输最终 SAVED；输出逐字节一致；调度队列/在途/tx 槽归零与峰值断言通过。
- 回归：所有原有小文件/恢复/取消/加载/双工测试通过；共 74 测试。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 74 通过（新增 m0_4_streaming 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 26 passed, 0 failed |

## 未测项与已知限制

- 未在发送期间并发修改源文件；`blake3_file` 与 `send_source_range` 分别打开读取文件，若在两次读取之间文件改变，块读取可能读出新内容但 `file_size` 仅比较 metadata.size；未做快照/锁文件。
- 每块仍在内存分配 Vec（≤ manifest.block_bytes，最大 4 MiB），D 待发帧/pending 另有一份；未测真实 RSS 峰值/内存上界，未实现零拷贝/sendfile。
- 接收端逐块 fsync + 每块打开/关闭文件，未做批量/流式写优化；小文件测试与 150,000 字节覆盖，不做 10 GB 实测。
- 正式 10 GB/10000/3 轮/P99/资源基准、双机/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：移除 hashing.rs/流式测试，还原 common/send/files 的整文件读取与 data 的 flush 变更，还原 OpenSpec/WORK 并删除本证据。
