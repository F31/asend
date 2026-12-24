## Why

现有 UDP mDNS 后端只有单包 respond_once/browse，缺少持续响应循环；mDNS 守护需要周期性收查询、应答并在停止信号退出。

## What Changes

- UdpMdnsBackend 新增 serve_loop(stop: Arc<AtomicBool>, poll_timeout): 循环带超时收包并调用 respond_query，超时继续，stop 为 true 后返回累计应答数；IO 错误返回 Backend。
- 环回测试：注册 T 广告后线程运行 serve_loop，客户端查询收到候选，设置 stop 后线程退出且 answered>=1。

## Capabilities
### New Capabilities
- `m0-4-mdns-daemon`: mDNS 守护响应循环与停止。

## Impact
- 修改 `src/mdns_udp.rs`、`tests/m0_4_mdns_udp.rs`；更新 WORK/OpenSpec。
