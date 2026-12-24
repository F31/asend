## Why

D02 P06: 最后清单页后等待人工确认最多 300 秒；未接受前控制断开丢弃待确认邀请；同意后持久登记并回 ACCEPT，拒绝回 REJECT。此前接收端立即接受，无人工确认窗口。

## What Changes

- FileError 增 ConfirmTimeout；新增异步 ManifestConfirmation trait（返回 boxed future）。
- TransferTimeouts 增 confirm 默认 300s；发送端等待 ACCEPT 使用 confirm 时限。
- 接收新增 direct/scheduled `_with_confirmation` 入口；在策略审查后、持久登记/ACCEPT 前等待确认，同时 select 控制面：STATUS 回 LIST、CANCEL/断连/异常丢弃邀请；拒绝回 REJECT(code)，超时回 REJECT(CONFIRM_TIMEOUT) 并返回 ConfirmTimeout。
- 新增允许/拒绝/超时/控制断开测试。

## Capabilities
### New Capabilities
- `m0-4-manual-confirm`: 文件邀请人工确认 300 秒窗口与拒绝/超时/断开处理。

## Impact
- 修改 `files.rs`、`transfer/common.rs`、`transfer/send.rs`、`transfer/receive.rs`、`transfer.rs`、测试；更新 WORK/OpenSpec。
