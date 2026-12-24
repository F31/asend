## Why

CLI 接受模式的信任绑定只在内存构造，重启即丢失；无头节点需要重启后继续接受已批准对端。

## What Changes

- 接受模式启动时若 `data-dir/bindings.json` 存在则用 BindingStore::load 加载，解析失败 stderr `asend-node bindings failed` 退出1且不覆盖原文件；不存在则空 store；再合并命令行 --trust 条目（冲突沿用 store 错误）。
- ready `trusted=N` 反映加载+命令行合并后的绑定数；shutdown 成功且 runtime 停机后保存 bindings.json（保存失败报错退出1）。
- 测试：端到端首次信任接入后检查 bindings.json，去 --trust 重启仍 trusted=1 且同客户端可再次握手；损坏 bindings.json 启动退出1且文件不变。

## Capabilities
### New Capabilities
- `m1-node-bindings-store`: node 信任绑定持久化/恢复。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
