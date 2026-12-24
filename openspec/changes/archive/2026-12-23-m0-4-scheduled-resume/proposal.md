## Why

对账遗留 backlog 2.7：scheduled 发送/接收已有端到端测试，但缺少断点后经调度器恢复的专项行为覆盖。

## What Changes

- 新增测试：接收端 receive_file_transfer_scheduled，发送端部分块后 D 断开，STATUS 确认 PAUSED，再用 resume_file_transfer_scheduled 续传至 SAVED。
- 断言双方 scheduler 队列/in_flight/Tx槽清零、输出文件内容一致。
- 无产品代码改动。

## Capabilities
### New Capabilities
- `m0-4-scheduled-resume`: scheduled 恢复专项行为验证。

## Impact
- 扩展 `tests/m0_4_transfer_scheduled.rs`；更新 WORK/OpenSpec。
