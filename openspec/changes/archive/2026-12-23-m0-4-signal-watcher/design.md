## Context
核心不依赖 UI；OS 信号适配放核心 signals 模块，注册与等待分离以便同步安装消除测试竞态。

## Goals / Non-Goals
**Goals:** 同步安装信号流；收到 SIGINT/SIGTERM/ctrl_c 调用 begin_shutdown_at；Unix 实测；错误区分 Io/Load。
**Non-Goals:** Windows 实机验证、SIGHUP、平台退出码/句柄注销、真实 fd 绑定、正式基准/双机。

## Decisions
1. ShutdownSignalWatcher::install 同步注册 tokio signal streams 并保存 LoadControl/timeout；wait(self) select 信号后 begin_shutdown_at(SystemTime::now(), timeout)。
2. 非 Unix 使用 tokio::signal::ctrl_c；错误封装 SignalError::{Io,Load}。
