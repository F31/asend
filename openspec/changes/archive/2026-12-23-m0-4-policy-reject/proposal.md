## Why

M0.4al 仅对条数/摘要失败发送 REJECT；业务需要可配置策略在落库前拒绝清单并带原因。

## What Changes

- 新增 `ManifestPolicy` trait（review -> Result<(), &'static str>）与默认 `AcceptAll`。
- receive_file_transfer_io 增加可选策略：在摘要/条数校验后、create_offer 前调用，拒绝时发送 REJECT(code) 并返回 Rejected(code)。
- 新增 direct/scheduled `receive_file_transfer_*_with_policy` 入口；现有入口保持兼容。
- 新增策略拒绝测试验证 REJECT code 与任务不落库。

## Capabilities
### New Capabilities
- `m0-4-policy-reject`: 可配置策略拒绝入口。

## Impact
- 修改 `files.rs`、`transfer/receive.rs`、`transfer.rs`；扩展 `tests/m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。
