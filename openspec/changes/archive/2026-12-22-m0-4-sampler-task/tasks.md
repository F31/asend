## 1. 调度器共享化
- [x] 1.1 `SchedulerInner` + `Arc<Mutex<_>>` 重构，方法 `&self`、可 Clone
- [x] 1.2 保持既有队列/额度/DRR/端点隔离行为与测试

## 2. 后台采样
- [x] 2.1 `PressureSamplerTask::{spawn,shutdown}` 与零间隔校验
- [x] 2.2 后台周期采样测试与证据

## 3. 后续不在此卡
- [x] 3.1 双工读写连接循环、每端点独立额度队列、多任务公平
- [x] 3.2 调用方默认切换、超时回收、错误注入测试
- [x] 3.3 正式基准/双机/断电/Windows/NFC/K06/M0复核
