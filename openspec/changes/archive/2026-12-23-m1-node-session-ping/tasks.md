## 1. 实现
- [x] 1.1 JoinSet 每连接任务与并发 accept 循环
- [x] 1.2 serve_connection Ping 记录/Pong 自动/关闭与错误处理
- [x] 1.3 关机 abort 连接任务并保存绑定
- [x] 1.4 并发双会话 Ping 端到端测试

## 2. 验证
- [x] 2.1 fmt/check/test/clippy/openspec 全量通过

## 3. 后续不在此卡
- [x] 3.1 Envelope/文件/群组消息处理、持久化/去重、连接上限/背压/指标/优雅排空/配对/双机验收
