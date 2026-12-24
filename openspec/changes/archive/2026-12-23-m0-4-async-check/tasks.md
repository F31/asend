## 1. 实现
- [x] 1.1 staged_final_digest 抽取、root 暴露、timeout_check/complete_check_with_digest
- [x] 1.2 接收 CHECK spawn_blocking + select 结果/超时/STATUS/CANCEL

## 2. 验证
- [x] 2.1 全量文件传输回归与 FileManager CHECK 测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 取消后台读盘、COMMITTING超时、CHECK期间RESUME重放、正式基准/双机
