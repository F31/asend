## 1. 实现
- [x] 1.1 receive_file_transfer_io 可选 load 并在 OPEN 前挂接
- [x] 1.2 direct/scheduled `_with_load` 入口，旧入口兼容

## 2. 验证
- [x] 2.1 完整接收 Rx 槽峰值/释放/保存测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 默认入口强制挂接、CREDIT/字节窗口、2MiB清单预算、暂停重入轮、正式基准/双机
