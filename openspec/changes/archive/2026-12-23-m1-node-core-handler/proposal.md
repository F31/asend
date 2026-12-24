## Why

节点会话语义原先只在 CLI main 中；桌面与无头需共用核心处理 Ping/Envelope/拒绝/回执，避免各端重复实现协议与存储规则。

## What Changes

- 新增 `asend_core::node::handle_message` 与 `NodeSessionEvent/NodeSessionError`：Ping/Pong 事件、Envelope 调 receive_envelope 落库/去重/回执、可识别错误按 result=3/4 回执、其他内部错误返回 Envelope 错误、未知消息返回 Unsupported。
- CLI `serve_connection` 改为调用核心 handle_message，仅保留日志、连接关闭/停机/退出编排；行为与既有端到端测试保持一致。
- 验证：全部 CLI 集成测试（Ping/Envelope/重复/重启/拒绝/等级1/2/3/重试/配对）继续通过。

## Capabilities
### New Capabilities
- `m1-node-core-handler`: 共享核心节点会话消息处理。

## Impact
- 修改 `crates/asend-core/src/lib.rs`、`node.rs`、`crates/asend-cli/src/main.rs`；更新 WORK/OpenSpec。
