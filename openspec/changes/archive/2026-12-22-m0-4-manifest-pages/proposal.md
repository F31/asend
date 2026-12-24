## Why

发送端按固定 50 条分页，超长路径清单页可能超过控制帧 65,536 字节上限，导致合法清单无法发送。契约要求分页不跨页拆条、每页不超过协商控制帧上限。

## What Changes

- 发送端按每页最多 50 条且编码后帧不超过 `MAX_CONTROL_FRAME` 动态分页，单条超限返回错误。
- 发送端移除整表 entries 转 chunks 的重复路径，使用 manifest_pages 生成页面。
- 新增清单分页字节预算单元测试。

## Capabilities
### New Capabilities
- `m0-4-manifest-pages`: 清单页字节预算与连续分页。

## Impact
- 修改 `transfer/common.rs`、`transfer/send.rs`；更新 WORK/OpenSpec。
