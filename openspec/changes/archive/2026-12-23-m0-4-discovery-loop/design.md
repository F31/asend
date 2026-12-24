## Context
现有 respond_once/probe_once 是单次自由函数；无组合循环。平台生命周期可由调用方通过 watch 停止信号控制（OS SIGINT/SIGTERM 由既有 signals 模块统一接入）。

## Goals / Non-Goals
**Goals:** 组合应答/主动探测/预算/节奏/缓存到异步循环；坏包不中断；stop watch 退出；测试实际 UDP 环回。
**Non-Goals:** mDNS/DNS-SD 注册浏览（按 D02 P03 委托系统/库，未引入依赖，拆分 2.4b2b2b2）、多网卡接口枚举/广播地址自动发现、真实平台信号端到端、双机。

## Decisions
1. DiscoveryService 用 Arc<UdpSocket> 允许在测试/调用方共享 socket；run 内 select recv/睡眠至下次节奏/stop.changed。
2. 收到 Probe 时复用 DiscoveryResponder.response_for（令牌桶+5s去重），睡眠 response_delay 后发送；解码失败静默忽略。
3. 周期到点调用 probe_round：随机非零 probe_id、对每个目标按 16KiB/分钟单预算 spend 后发送，待决 id 存 HashSet；匹配 Response 写入 DiscoveryCache。
4. 平台生命周期停止通过 watch<Receiver<bool>>；OS 信号由既有 ShutdownSignalWatcher 产生停机动作，调用方可桥接为 stop 信号（未直接耦合）。
