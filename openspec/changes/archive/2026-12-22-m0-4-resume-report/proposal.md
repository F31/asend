## Why

P08 规定恢复报告限 30 秒，超限关闭旧 C、丢弃半份列表并暂停；当前发送端逐条 ResumeState 各自等待 30 秒，多页慢速回复可超出总时限。

## What Changes

- 发送端为 RESUME_STATE 列表设置单一 `manifest_page`（默认 30s）总截止时间；每次接收使用剩余时间；超时返回 Io("resume state timeout")。
- 新增多页回复总耗时超过时限的失败测试（先红灯）。

## Capabilities
### New Capabilities
- `m0-4-resume-report`: 恢复报告总时限与半份列表丢弃。

## Impact
- 修改 `transfer/send.rs`；扩展 `tests/m0_4_file_timeouts.rs`；更新 WORK/OpenSpec。
