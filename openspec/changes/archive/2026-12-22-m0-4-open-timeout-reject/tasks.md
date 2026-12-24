## 1. 实现
- [x] 1.1 接收等待 D 的 ready 超时与暂停
- [x] 1.2 FileError::Rejected 与发送/恢复 ACCEPT 等待 REJECT 映射

## 2. 验证
- [x] 2.1 等待 D 超时测试、REJECT code 传递测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 接收端策略拒绝入口、CHECK 异步 60s、COMMITTING 本地阶段保护、正式基准/双机
