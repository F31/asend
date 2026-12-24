## 1. 实现
- [x] 1.1 platform::ShutdownHandle 真实 OS 句柄 RAII 绑定
- [x] 1.2 PlatformExit 与 wait_with_exit 信号原因/退出码
- [x] 1.3 LoadControl handles()/timers() 只读计数

## 2. 验证
- [x] 2.1 Unix 真实 OwnedFd 绑定/释放/停止拒绝与 SIGTERM 原因测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 Windows 实机信号/退出码/句柄测试、SIGHUP、真实进程 exit 集成、断电/双机
