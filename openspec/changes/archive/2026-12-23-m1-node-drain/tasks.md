## 1. 实现
- [x] 1.1 watch 停机信号与 serve_connection select
- [x] 1.2 主循环广播、draining 输出、限时排空与超时 abort
- [x] 1.3 保连接 SIGTERM 排空/客户端断开/退出码测试

## 2. 验证
- [x] 2.1 fmt/check/test/clippy/openspec 全量通过

## 3. 后续不在此卡
- [x] 3.1 完成未处理事务/最后回执/优雅关闭协议握手/背压/指标/配对流程/双机验收
