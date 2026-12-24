## 1. 实现
- [x] 1.1 pause_queued 保存并释放预算
- [x] 1.2 resume_paused 原子重申请与按类别入队、撤权过滤
- [x] 1.3 revoke/关机/QueueStats 与 paused 对账

## 2. 验证
- [x] 2.1 暂停恢复/撤权/预算失败回滚测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 在途取消、暂停队列持久化、CREDIT/字节窗口、默认入口强制挂接、正式基准/双机
