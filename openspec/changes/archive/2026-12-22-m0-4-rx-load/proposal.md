## Why

M0.4ab 提供了 DataChannel 级 Rx 槽背压，但高层 receive_file_transfer* 未挂接 LoadControl，实际文件接收流程不生效。

## What Changes

- receive_file_transfer_io 增加可选 `(Arc<LoadControl>, Subject)`；接受的 DataChannel 在 receive_open 前 attach_load。
- 新增 `receive_file_transfer_with_load` 与 `receive_file_transfer_scheduled_with_load` 入口；现有入口传 None 保持兼容。
- 新增完整文件接收测试断言峰值 Rx 槽=1、结束后归 0 并成功保存。

## Capabilities
### New Capabilities
- `m0-4-rx-load`: 高层接收 LoadControl 挂接。

## Impact
- 修改 `transfer/receive.rs`、`transfer.rs`；扩展 `tests/m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。
