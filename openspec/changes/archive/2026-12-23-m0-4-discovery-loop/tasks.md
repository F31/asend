## 1. 实现
- [x] 1.1 DiscoveryService 组合 UDP 收包/应答/周期探测/缓存
- [x] 1.2 stop watch 生命周期退出与坏包容忍
- [x] 1.3 probe_round 预算发送与待决 Response 缓存

## 2. 验证
- [x] 2.1 UDP 环回应答+停止、主动探测发包、响应缓存测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 mDNS/DNS-SD 系统库委托、多网卡广播地址自动发现、真实平台信号/接口权限、双机
