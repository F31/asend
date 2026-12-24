## 1. 实现
- [x] 1.1 handles/timers 计数与 acquire/release 校验
- [x] 1.2 begin_shutdown_at/finish_shutdown_at 超时强停与 timed_out 报告
- [x] 1.3 LoadControl 对应封装

## 2. 验证
- [x] 2.1 资源归还/阻塞/超时/缺失依赖测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 OS 进程信号钩子/平台退出集成、实际 fd/timer 绑定、正式基准/双机
