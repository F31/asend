## 1. 实现
- [x] 1.1 条数不匹配发送 REJECT INVALID_MANIFEST
- [x] 1.2 摘要/总字节不匹配发送 REJECT MANIFEST_MISMATCH

## 2. 验证
- [x] 2.1 摘要不匹配 REJECT 与无落库测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 可配置策略拒绝入口、CHECK/COMMITTING、正式基准/双机
