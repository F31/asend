## 1. 实现
- [x] 1.1 DiscoveryResponder 令牌桶（8/s，突发16）
- [x] 1.2 来源+probe_id 5秒去重，先去重后扣令牌
- [x] 1.3 response_for 纯决策与 respond_once 异步发送

## 2. 验证
- [x] 2.1 突发/补充/去重测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 随机0～400ms延迟、多接口桶、主动探测预算、mDNS、正式基准/双机
