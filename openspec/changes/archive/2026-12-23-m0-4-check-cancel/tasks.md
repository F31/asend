## 1. 实现
- [x] 1.1 blake3_file_cancellable/staged_final_digest_cancellable 协作取消
- [x] 1.2 接收 CHECK 超时/CANCEL 置位取消

## 2. 验证
- [x] 2.1 取消/一致性测试与全量门禁；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 单次 read 系统调用中断、COMMITTING rename/fsync 取消、正式基准/双机
