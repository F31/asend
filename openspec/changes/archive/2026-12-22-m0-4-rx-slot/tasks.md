## 1. 实现
- [x] 1.1 DataReadHalf load/target 与 RxFileSlot RAII
- [x] 1.2 attach_load 挂接读写；receive_open 预留 Rx 槽且失败不消费票据

## 2. 验证
- [x] 2.1 Rx 槽背压/票据保留/释放测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 接收字节/CREDIT 窗口、暂停重入轮、2MiB 清单预算、正式基准/双机
