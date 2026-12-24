## 1. 实现
- [x] 1.1 ManifestPolicy trait 与 AcceptAll
- [x] 1.2 接收内部可选策略、落库前审查、REJECT+Rejected
- [x] 1.3 direct/scheduled `_with_policy` 入口

## 2. 验证
- [x] 2.1 策略拒绝 REJECT/不落库测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 异步策略/UI、人工确认、CHECK/COMMITTING、正式基准/双机
