## Why

NodeBudget 提供 Rx 文件槽但 DataChannel 接收路径从未预留，多个接收任务可绕过每方向 4 槽限制。需要接收 OPEN 成功时占用 Rx 槽、断开/丢弃时归还，槽满在消费票据前拒绝。

## What Changes

- DataReadHalf 增加 load/target 与 RAII RxFileSlot；DataChannel::attach_load 同时挂接读写半部。
- receive_open 在消费票据前检查退出/撤权并预留 Rx 槽；槽满返回 FileSlotsExhausted 且不消费票据；DataReadHalf 丢弃自动归还。
- 新增背压与释放测试。

## Capabilities
### New Capabilities
- `m0-4-rx-slot`: D 接收 Rx 槽位背压。

## Impact
- 修改 `data.rs`；扩展 `tests/m0_4_load.rs`；更新 WORK/OpenSpec。
