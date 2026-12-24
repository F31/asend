## Why

发送端在 D OPEN 后计算源摘要并发送块，DATA_READY 后直接提交；源文件在传输期间变化时不会报告 SOURCE_CHANGED，也可能提交与已发送内容不一致的结果。

## What Changes

- 发送端在 DATA_READY 后重新计算源摘要；与发送前摘要不一致或源大小变化时发送 CANCEL 并返回 `FileError::SourceChanged`。
- 恢复传输在打开 D 前固定摘要并在 READY 后复核，同样取消并报错。
- 源文件大小变化映射为 SourceChanged；新增测试通过接收端在 DATA_READY 前修改源文件验证取消与错误。

## Capabilities
### New Capabilities
- `m0-4-source-changed`: 源变化检测、取消与错误。

## Impact
- 修改 `transfer/common.rs`、`transfer/send.rs`、`files.rs`；扩展 `tests/m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。
