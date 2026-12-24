## Why

接收端发现清单条数或摘要不匹配时直接返回错误并关闭连接，违反 P06“拒绝用 REJECT 加原因”，发送端只能看到连接断开而拿不到原因。

## What Changes

- 清单条数不匹配时发送 `REJECT(code=INVALID_MANIFEST)` 后返回原错误。
- 清单摘要/总字节不匹配时发送 `REJECT(code=MANIFEST_MISMATCH)` 后返回原错误，不持久化任务。
- 新增摘要不匹配收到 REJECT 且任务保持 Unknown 的测试。

## Capabilities
### New Capabilities
- `m0-4-manifest-reject`: 清单校验失败的 REJECT 响应。

## Impact
- 修改 `transfer/receive.rs`；扩展 `tests/m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。
