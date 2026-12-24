## 1. 实现
- [x] 1.1 FileManager resume_at：Recover 并发 BUSY
- [x] 1.2 transfer_resumes 持久化与同 resume_id 原区间/票据重放
- [x] 1.3 接收等待 D 处理 RESUME 重放

## 2. 验证
- [x] 2.1 FileManager BUSY/重放/消费后拒绝测试
- [x] 2.2 网络等待 D 重放并完成传输测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 原 C 身份严格绑定、恢复报告 30s、CHECK 异步 60s、正式基准/双机等
