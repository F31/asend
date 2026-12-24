## Why

固定群逐端分发仍直发 Envelope，未接入调度器；同时 `TransferIo` 命名与职责可泛化为业务/数据连接 IO。需要提供群组调度版本并在准备任何投递前校验端点键映射，保留既有直发接口。

## What Changes

- 将 `transfer_io` 重命名为 `connection_io`，`TransferIo` 改为 `ConnectionIo`，供传输与群组共用。
- 新增 `dispatch_fixed_group_scheduled`，显式接收调度器与 `Subject -> [u8;16]` 端点键映射；缺失键在写入任何投递前返回 `MissingEndpointKey`。
- 保持 `dispatch_fixed_group` 直发包装，行为不变。
- 新增/更新群组调度与缺失键无部分写入测试。

## Capabilities
### New Capabilities
- `m0-4-group-scheduled`: 固定群经调度器逐端分发。

## Impact
- 修改 `group.rs`、重命名 `connection_io.rs`、更新 transfer 模块引用与测试；新增群组测试；更新 `WORK.md`/OpenSpec。
