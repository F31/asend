## Why

后台 CHECK 摘要任务在超时/取消后仍继续读写磁盘直至完成；需要协作取消标志在块间检查并尽快退出。

## What Changes

- 新增 blake3_file_cancellable 与 staged_final_digest_cancellable，每 64KiB 块读取前后检查 AtomicBool；取消返回 CheckCancelled。
- 接收端 CHECK 创建取消标志，超时或收到 CANCEL 时置位；后台任务协作退出，结果丢弃。
- 新增立即取消/未取消内容摘要一致性测试。

## Capabilities
### New Capabilities
- `m0-4-check-cancel`: 后台 CHECK 读盘协作取消。

## Impact
- 修改 `hashing.rs`、`files.rs`、`transfer/receive.rs`；扩展 `tests/m0_3_files.rs`；更新 WORK/OpenSpec。
