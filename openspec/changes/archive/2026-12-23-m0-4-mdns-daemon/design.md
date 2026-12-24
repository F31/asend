## Context
系统/UI 守护需持续响应 mDNS 查询；本卡提供可停止的同步轮询循环，可由宿主线程运行；不依赖 tokio，不与网络协议解析混在一起。

## Goals / Non-Goals
**Goals:** 持续收包/应答/超时继续/停止退出/计数；真实环回 UDP 测试。
**Non-Goals:** 系统 Bonjour 库/OS 网卡权限 API/真实 5353 组播/异步运行时集成/冲突检测/随机延迟/双机。

## Decisions
1. serve_loop 读取 Arc<AtomicBool> 停止信号与 poll_timeout，循环检查停止后带超时 recv_from；超时/ WouldBlock 继续。
2. 每个数据报委托 respond_query（忽略响应包、服务匹配、已知答案 TTL 抑制），累计实际应答数；其他 IO 错误立即返回。
3. 使用 std UdpSocket 同步接口；调用方将阻塞循环放独立线程，避免阻塞核心异步运行时。
