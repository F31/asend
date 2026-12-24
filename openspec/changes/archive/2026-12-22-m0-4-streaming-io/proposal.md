## Why

发送端摘要与分块发送、接收端暂存摘要目前用 `fs::read` 将整文件读入内存，10 GB 背景文件无法在有限内存内完成，违背轻量化目标。需要将文件摘要与块发送改为有界缓冲流式读取。

## What Changes

- 新增 `hashing::blake3_file`：64 KiB 固定缓冲流式计算文件大小与 BLAKE3 摘要。
- 发送端 `source_final_digest` 与 `send_source_range` 改用流式摘要/按块 seek+read_exact，不再整文件入内存；校验源大小未变。
- 接收端 `compute_staged_final_digest` 改用流式摘要，保持零字节与缺失块错误语义。
- 新增流式摘要行为测试，并用更大文件覆盖多块/多摘要缓冲传输。

## Capabilities
### New Capabilities
- `m0-4-streaming-io`: 文件摘要与发送流式读取。

## Impact
- 新增 `hashing.rs`、测试 `m0_4_streaming.rs`；修改 `lib.rs`、`files.rs`、`transfer/common.rs`、`transfer/send.rs` 与 scheduled 传输测试。
