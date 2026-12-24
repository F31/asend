## 1. 实现
- [x] 1.1 InFlightWork 跟踪与 ScheduledWork.started_at
- [x] 1.2 cancel_in_flight/expire_in_flight_at/complete 幂等与预算归还
- [x] 1.3 with_in_flight_timeout 接入 sample_pressure

## 2. 验证
- [x] 2.1 在途超时/显式取消/重复 complete/混合公平测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 协议取消帧、真实网络在途取消端到端、持久化在途、正式基准/双机
