## Why

节点缺少信任撤销入口，且 accept 路径未传递 BindingStore 的 revoked 列表；需要能撤销已保存绑定并让对端无法再握手。

## What Changes

- BindingStore 增 `revoked()` 只读访问器；CLI 接受模式构造绑定后取得 revoked 快照并传入 `accept_one`。
- CLI 增可重复 `--revoke ENDPOINT`（32字节hex），需主体配置；启动加载/合并信任后调用 `revoke`（移除绑定并记录 revoked），ready `trusted` 反映撤销后数量；保存时沿用 bindings.json 持久化撤销状态。
- 测试扩展：正常接入/重启后，以 `--revoke client_endpoint` 启动断言 trusted=0 且原客户端 connect_business 失败，停机保存；再去掉 --revoke 重启仍 trusted=0；非法 --revoke 退出2。

## Capabilities
### New Capabilities
- `m1-node-revoke`: node 启动撤销信任并拒绝对端。

## Impact
- 修改 `pairing.rs`、`asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
