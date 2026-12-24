# m0-4-discovery-loop Specification

## Purpose
TBD - created by archiving change m0-4-discovery-loop. Update Purpose after archive.
## Requirements
### Requirement: 发现 UDP 循环与停止信号
系统 MUST 提供发现服务循环，忽略无法解码的 UDP 包，按预算与去重/随机延迟回应合法 Probe，按 30s+随机抖动的节奏发送受 16KiB/分钟预算约束的主动 Probe，并把匹配待决 Probe 的 Response 写入缓存；MUST 在停止信号为 true 或关闭时退出。

#### Scenario: 坏包与合法探针
- **WHEN** 先发送坏包再发送合法 Probe，并随后发出停止信号
- **THEN** 服务继续运行并回发带实例/端口/别名的 Response，然后正常退出

#### Scenario: 主动探测与缓存
- **WHEN** 调用 probe_round 发送探测并对匹配 Probe 的 Response 调用 handle_datagram
- **THEN** 目标收到 Probe，缓存出现对应地址/实例/别名候选

