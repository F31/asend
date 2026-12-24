## Why

本地只读诊断 CLI 需要明确失败边界：损坏数据库不得覆盖或产生部分输出，非法参数应快速失败。

## What Changes

- 测试 console 对非法 messages.db 输出 `asend-console failed` 退出1、原文件字节不变、stdout 为空。
- 测试 console 未知参数输出 usage 退出2。
- 任务拆分：m1-console-telemetry 2.3 拆为 2.3a 边界失败测试（已勾选）与 2.3b 权限/撤权/离线恢复负向（未完成）。

## Capabilities
### New Capabilities
- `m1-console-boundary`: console 边界失败测试。

## Impact
- 修改 `asend-cli/tests/node.rs`、m1-console-telemetry tasks；更新 WORK/OpenSpec。
