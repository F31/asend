## Why

发送端连接/发送/等级回执/落库逻辑此前位于 CLI main；桌面端无法复用。需提取到核心库统一等级与回执语义。

## What Changes

- 新增 `asend_core::node::{send_envelope, SendContext, SendOutcome, NodeSendError}`：connect_business→send Envelope→等级1 complete_local_write / 等级2/3 匹配 Receipt+apply_receipt；返回 result/endpoint/state。
- CLI run_send 重试循环改为调用核心 send_envelope，保留参数解析、outbound prepare、绑定注册、重试/attempt 日志、状态校验与输出。
- 全部 CLI send 集成测试（等级1/2/3、拒绝、重试失败保留Queued、配对后发送）继续通过。

## Capabilities
### New Capabilities
- `m1-node-core-send`: 共用核心发送 Envelope 与回执应用。

## Impact
- 修改 `crates/asend-core/src/node.rs`、`crates/asend-cli/src/main.rs`；更新 WORK/OpenSpec。
