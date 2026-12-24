## Why

1.4b 要求进程信号触发停机与退出超时；核心已具备 begin_shutdown_at/finish_shutdown_at，但缺少 OS 信号到 LoadControl 停机的适配入口。

## What Changes

- 新增 signals 模块：ShutdownSignalWatcher::install(load, timeout) 同步注册 Unix SIGINT/SIGTERM（非 Unix ctrl_c）；wait() 接收后调用 begin_shutdown_at(now, timeout)。
- tokio 启用 signal feature（新增传递依赖 signal-hook-registry 1.4.9，Unix 平台；MIT/Apache-2.0 兼容）。
- 新增 Unix 测试：安装后向当前测试进程发送 SIGTERM，watcher 完成并将 Lifecycle 置 Stopping。
- Windows ctrl_c 分支提供 cfg 代码但本机无法实测。

## Capabilities
### New Capabilities
- `m0-4-signal-watcher`: 进程信号监听与停机触发。

## Impact
- 修改 `Cargo.toml`、`src/lib.rs`，新增 `src/signals.rs`；新增 `tests/m0_4_shutdown_signal.rs`；更新 WORK/OpenSpec。
