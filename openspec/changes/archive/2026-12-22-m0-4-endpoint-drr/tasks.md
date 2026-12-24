## 1. 实现
- [x] 1.1 EndpointDrr 封装每端点队列/deficits/借用/上限
- [x] 1.2 SchedulerInner 端点 map/轮转顺序与定向取批
- [x] 1.3 revoke/shutdown/reclaim/stats/pressure 适配端点结构

## 2. 验证
- [x] 2.1 端点隔离测试与既有 DRR/回收/撤权测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 端点内按目标轮转、在途超时、自动回收触发、正式基准/双机
