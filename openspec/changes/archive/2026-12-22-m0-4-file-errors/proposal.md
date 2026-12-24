## Why

数据阶段发生块摘要错误、乱序或缺块时，接收端只暂停并静默等待新 D；发送端只能等控制超时，无法获知 OUT_OF_ORDER/BLOCK_HASH_MISMATCH 等原因。

## What Changes

- WRITING 数据循环收到数据错误时保持既有暂停/断开 D 语义，并通过 C 发送 STATE（PAUSED、代次、reason=错误文本）。
- 新增测试：发送摘要错误的 BLOCK，控制通道收到 State(PAUSED, reason 含 BLOCK_HASH_MISMATCH)，任务存储 PAUSED。

## Capabilities
### New Capabilities
- `m0-4-file-errors`: 数据阶段错误原因上报。

## Impact
- 修改 `transfer/receive.rs`；新增 `tests/m0_4_file_errors.rs`；更新 WORK/OpenSpec。
