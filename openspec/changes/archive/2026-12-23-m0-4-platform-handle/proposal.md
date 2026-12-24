## Why

停机控制器此前只有手工 handle 计数，未与真实 OS 句柄生命周期绑定；信号 watcher 也只触发停机不返回原因/退出码。1.4b2 要求平台信号、退出码与 OS 句柄绑定。

## What Changes

- 新增 platform 模块：OwnedOsHandle/RawOsHandle（Unix OwnedFd/RawFd，Windows OwnedHandle/RawHandle）；ShutdownHandle::bind 持有真实 OS 句柄并 acquire_handle，Drop 关闭句柄并 release_handle（停止状态拒绝新绑定）。
- PlatformExit{Normal,Interrupt,Terminate,CtrlC}.code() 常规退出码 0/130/143；ShutdownSignalWatcher 新增 wait_with_exit 返回触发原因并开始 Stopping；旧 wait 兼容。
- LoadControl 暴露 handles()/timers() 计数供测试与证据。
- 测试真实 /dev/null OwnedFd 绑定/raw_handle/Drop 释放/Stopping 后 Busy；Unix SIGTERM 测试断言原因 Terminate 与 143。

## Capabilities
### New Capabilities
- `m0-4-platform-handle`: OS 句柄生命周期绑定与平台退出原因/退出码。

## Impact
- 新增 `src/platform.rs`、`tests/m0_4_platform_handle.rs`；修改 `signals.rs`、`load.rs`、lib；更新 WORK/OpenSpec。
