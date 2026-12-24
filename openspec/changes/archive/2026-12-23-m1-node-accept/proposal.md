## Why

M1 监听端口此前仅绑定未接入业务接受；共享运行时需要把监听器与已有 TLS/Hello/AGREE 接受流程接通并验证绑定激活。

## What Changes

- NodeRuntime 新增 `accept_one(policy, identity, config, expected_remote_pin, revoked, bindings, now)`：未绑定 listener 返回 Io 错误；否则调用既有 `accept_business`，成功路径保持 AGREE 后绑定激活。
- 测试：环回 server runtime listen + accept_one，client connect_business 完成 TLS/Hello/AGREE，双方绑定激活、peer endpoint 正确，随后 runtime shutdown checkpoint 成功；未监听 runtime accept_one 报错。

## Capabilities
### New Capabilities
- `m1-node-accept`: 运行时监听器接受已批准业务连接。

## Impact
- 修改 `runtime.rs`、`tests/m0_4_runtime.rs`；更新 WORK/OpenSpec。
