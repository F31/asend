## 1. 实现
- [x] 1.1 OPEN 校验改用 current_ms 实时判断
- [x] 1.2 TicketExpired 发送 STATE(TICKET_EXPIRED) 并保持控制

## 2. 验证
- [x] 2.1 过期票据 STATE 网络测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 可注入时钟、原C绑定、人工确认300s、CHECK异步、正式基准/双机
