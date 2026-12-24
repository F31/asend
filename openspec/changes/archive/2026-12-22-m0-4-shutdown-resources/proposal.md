## Why

K03 要求停机排空队列、保存检查点并收回定时器与文件句柄，且测试注入停机超时、缺失依赖与进程退出；当前 ShutdownController 无资源计数和超时强停。

## What Changes

- ShutdownController 记录 handles/timers 计数，提供 acquire/release（缺失依赖释放返回 InvalidState，停机后不可再获取）。
- 新增 `begin_shutdown_at(now, timeout)` 与 `finish_shutdown_at(now)`；正常完成要求检查点已保存且资源归零（否则 InvalidState/Busy）；超时后强制停止并清零资源，报告 `timed_out=true`。
- ShutdownReport 增加 `timed_out`；LoadControl 暴露对应方法。
- 新增资源归还、Busy 阻塞、超时强停与缺失依赖测试。

## Capabilities
### New Capabilities
- `m0-4-shutdown-resources`: 停机资源回收与退出超时。

## Impact
- 修改 `load.rs`；扩展 `tests/m0_4_load.rs`；更新 WORK/OpenSpec。
