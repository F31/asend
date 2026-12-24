## Why

Console 与后续桌面/移动需要统一只读脱敏快照接口；CLI 不应直接拼装 counts/sanitized_snapshot。

## What Changes

- node 模块新增 `NodeSnapshot { counts, deliveries }` 与 `read_snapshot(&MessageStore)`；复用 counts/sanitized_snapshot。
- CLI `console` 改为调用 `read_snapshot`，输出格式保持不变。
- 既有 console 端到端测试保持通过。

## Capabilities
### New Capabilities
- `m1-core-snapshot`: 核心稳定只读脱敏快照接口。

## Impact
- 修改 `crates/asend-core/src/node.rs`、`crates/asend-cli/src/main.rs`；更新 WORK/OpenSpec。
