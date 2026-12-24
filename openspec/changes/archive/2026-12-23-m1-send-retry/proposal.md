## Why

发送失败时 outbound 保留 Queued 但 CLI 只尝试一次；需要有限重试参数以应对短暂连接失败，同时保留最终失败退出与排队状态。

## What Changes

- send 增 `--retries N`（0..=100，默认0）与 `--retry-delay-ms N`（默认100ms）；非法 retries 退出2；总尝试 N+1。
- 每次尝试新建业务连接发送同一 Envelope 并等匹配 Receipt；连接/发送/回执失败打印含 `attempt=i/total` 的错误并在剩余尝试前 sleep 延迟；成功后应用 Receipt 并输出 state=delivered；全部失败退出1且 outbound 保持 Queued。
- 测试：连接失败测试带 --retries 2 --retry-delay-ms 1 断言 stderr 含 attempt=1/3 与 attempt=3/3 并仍 queued；缺参/非法 retries 测试扩展。

## Capabilities
### New Capabilities
- `m1-send-retry`: CLI send 有限重试。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
