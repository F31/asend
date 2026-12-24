## 1. 实现
- [x] 1.1 核心 send_envelope/SendContext/SendOutcome/NodeSendError
- [x] 1.2 CLI run_send 改为调用核心并保持重试/输出/错误文案
- [x] 1.3 既有 CLI send 集成测试全量回归

## 2. 验证
- [x] 2.1 fmt/check/test/clippy/openspec 全量通过

## 3. 后续不在此卡
- [x] 3.1 重试策略/队列/文件群组/配对/桌面UI/指标/真实双机验收
