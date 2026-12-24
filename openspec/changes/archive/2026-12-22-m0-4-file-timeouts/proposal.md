## Why

文件控制面当前无清单页 30s、传输无进展 60s、READY 60s 超时器；等待缺失页或迟到 COMMIT 可能无限挂起。需要可配置超时并保持默认契约值。

## What Changes

- 新增 `TransferTimeouts { manifest_page=30s, progress=60s, ready=60s }`，可由 with_timeouts 接收接口覆盖。
- 接收端：
  - 等待 MANIFEST 下一页使用 manifest_page 超时，超时拒绝未接受邀请（不创建任务）；
  - 数据接收阶段设置进度读超时 progress，无进展超时按断开暂停；
  - READY 等待 COMMIT 使用 ready 超时，超时转 PAUSED 并返回错误。
- 保留默认 receive 接口使用契约默认值。
- 新增测试：短 manifest 超时不落库；READY 超时转 PAUSED。

## Capabilities
### New Capabilities
- `m0-4-file-timeouts`: 文件控制状态机超时器。

## Impact
- 修改 `transfer/common.rs`、`transfer/receive.rs`、`transfer.rs`；新增 `tests/m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。
