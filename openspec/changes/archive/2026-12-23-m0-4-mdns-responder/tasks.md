## 1. 实现
- [x] 1.1 decode_mdns_candidates/decode_mdns_known_answers
- [x] 1.2 respond_query 服务匹配与已知答案 TTL 抑制
- [x] 1.3 respond_once 读超时单包处理

## 2. 验证
- [x] 2.1 环回查询回应/高TTL抑制/低TTL回应测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 系统库/OS网卡权限/真实5353组播守护/随机延迟/冲突检测/双机
