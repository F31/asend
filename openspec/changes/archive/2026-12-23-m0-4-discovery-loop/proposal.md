## Why

发现编解码、应答预算/延迟与 30 秒节奏/抖动均已实现，但缺少实际 UDP 循环把收包、应答与周期主动探测串起来，也没有生命周期停止信号入口。

## What Changes

- 新增 DiscoveryService：持有 Arc<UdpSocket>、DiscoveryResponder、DiscoveryCadence、DiscoveryProbeBudget 与 DiscoveryCache。
- run(stop watch) 事件循环：周期到点主动探测（随机 probe_id、按预算发送到目标）；收 UDP 包：非法包忽略，Probe 经应答预算/去重与随机 0～400ms 延迟回包，Response 匹配待决探测写入缓存；stop=true/通道关闭退出。
- 暴露 probe_round/handle_datagram/remember_probe/candidates 便于测试与调用。
- 新增 UDP 环回测试：坏包忽略+合法探针应答+停止；主动探测发包；主动应答缓存。

## Capabilities
### New Capabilities
- `m0-4-discovery-loop`: 发现 UDP 循环驱动与生命周期停止。

## Impact
- 修改 `discovery.rs`；新增 `tests/m0_4_discovery_loop.rs`；更新 WORK/OpenSpec。
