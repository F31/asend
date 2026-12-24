## Context
手工 acquire/release handle 可能与实际 fd/socket 生命周期脱节；信号处理只返回 () 无原因；Windows 实机不可在本 Linux 环境验证。

## Goals / Non-Goals
**Goals:** 本机（Unix）真实 OS 句柄与停机计数 RAII 绑定；信号原因与常规退出码；SIGTERM 端到端原因断言；Windows 类型别名编译路径。
**Non-Goals:** Windows 实机信号/退出码/句柄验证与测试（拆分 1.4b2b，NOT_RUN）；SIGHUP；真实断电；实际进程 exit() 集成。

## Decisions
1. `OwnedOsHandle` Unix=OwnedFd、Windows=OwnedHandle（cfg）；ShutdownHandle Drop 先关闭句柄再 release_handle（忽略释放错误，计数由 acquire 保证）。
2. PlatformExit.code: Normal 0, Interrupt/CtrlC 130, Terminate 143（Unix 常规约定）；Windows 未实机验证。
3. ShutdownSignalWatcher::wait_with_exit 在 Unix select interrupt/terminate/ctrl_c 返回原因；触发 begin_shutdown_at 后返回；旧 wait 忽略原因。
4. LoadControl 增 handles()/timers() 只读访问用于绑定断言。
