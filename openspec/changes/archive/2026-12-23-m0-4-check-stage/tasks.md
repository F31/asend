## 1. 实现
- [x] 1.1 check_started_ms 列与 begin_check/complete_check 超时状态机
- [x] 1.2 data_end 兼容包装与 TransferTimeouts.check
- [x] 1.3 DataChannel deferred_end 与接收端 CHECK 拆分

## 2. 验证
- [x] 2.1 CHECK 超时/正常摘要测试与全量门禁；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 后台线程异步CHECK/并发控制面、COMMITTING本地阶段保护、正式基准/双机
