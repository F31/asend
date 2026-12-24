## Why

NodeBudget 已提供 2 MiB 全局清单处理缓冲预算，但接收端解析 MANIFEST 页时未预留；并发接收可能超出全局预算。

## What Changes

- 使用 with_load 的接收端在每页解析时按该页编码帧字节预留 LoadControl manifest 预算；成功后于 create_offer/accept 后释放，错误路径 RAII 释放。
- 预算不足发送 REJECT(MANIFEST_BUDGET) 并返回 FileError::Load(ManifestBudgetExceeded)，不落库。
- 新增全局预算占满时拒绝测试，并在成功接收测试断言 manifest_bytes 归零。

## Capabilities
### New Capabilities
- `m0-4-manifest-budget`: 清单处理全局预算接入。

## Impact
- 修改 `transfer/receive.rs`；扩展 `tests/m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。
