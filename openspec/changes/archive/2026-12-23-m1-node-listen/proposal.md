## Why

无头节点需要真实监听入口；本卡先完成端口绑定、ready 回显和停机关闭，避免骨架只打印状态。

## What Changes

- NodeRuntime 持有可选 Tokio TcpListener；`listen(addr)` 通过 `bind_business_listener` 绑定并返回 local_addr；`local_addr()` 查询；shutdown 开始时先丢弃监听器再关闭采样/加载。
- CLI 增 `--listen ADDR`（SocketAddr，端口0可取临时端口）；解析失败退出2，绑定失败 `asend-node listen failed` 退出1；ready 行追加 `listen=IP:PORT`。
- 测试：`--listen 127.0.0.1:0` 启动后可 TCP 连接，SIGTERM 退出143后连接被拒；非法地址退出2。

## Capabilities
### New Capabilities
- `m1-node-listen`: node 监听端口绑定/关闭。

## Impact
- 修改 `runtime.rs`、`asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
