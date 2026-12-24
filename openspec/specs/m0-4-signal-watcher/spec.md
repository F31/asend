# m0-4-signal-watcher Specification

## Purpose
TBD - created by archiving change m0-4-signal-watcher. Update Purpose after archive.
## Requirements
### Requirement: 进程停机信号监听
ShutdownSignalWatcher MUST 同步安装信号监听并在收到 SIGINT/SIGTERM（Unix）或 Ctrl-C（非 Unix）后调用 LoadControl.begin_shutdown_at(now, timeout) 使生命周期进入 Stopping。

#### Scenario: Unix SIGTERM
- **WHEN** 安装 watcher(load, 2s) 并向进程发送 SIGTERM
- **THEN** wait 返回 Ok，load.lifecycle() 为 Stopping

