## Context
NodeRuntime 提供核心生命周期；CLI 之前只是 M0.1 脚手架。本卡只落无头启动/信号停机入口，不实现网络监听、配对、传输或桌面 UI。

## Goals / Non-Goals
**Goals:** `asend-cli node` 启动核心、ready 标识安全默认、信号停机并退出，测试实际子进程。
**Non-Goals:** 网络服务监听/配对/文件传输/群组命令；配置持久化；双机互传/r2 回归；Windows 实机。

## Decisions
1. main 解析唯一 `node` 参数，其他 usage exit 2；异步运行时用 workspace 已用 tokio 1 同特征集合。
2. run_node 先启动 NodeRuntime 再安装信号 watcher，确保安装完成后输出 ready；等待 cause 后调用 runtime.shutdown(now) 并打印 paused/checkpoint/timed_out 报告。
3. 正常信号停机以 PlatformExit.code() 退出（Unix SIGTERM=143）；错误路径 exit 1。
