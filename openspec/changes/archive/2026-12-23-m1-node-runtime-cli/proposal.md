## Why

NodeRuntime 核心骨架已有但无可执行无头入口；M1 节点运行时需要无界面入口启动核心并受生命周期信号优雅停机。

## What Changes

- asend-cli 增 `node` 子命令：启动 NodeRuntime（默认安全开关）、安装 ShutdownSignalWatcher、stdout 输出 ready 行（含 extensions/public/uploads false），等待 SIGINT/SIGTERM/CtrlC，触发后 shutdown 并输出 stopped 报告，按平台退出码退出。
- 未知/缺失子命令 usage 到 stderr 并退出 2；启动/信号/停机失败退出 1。
- asend-cli 添加 workspace 同版本 tokio 依赖（core 已使用同 crate/features，无新外部 crate）。
- 新增 CLI 进程集成测试：node 收到 SIGTERM 优雅停机退出 143 并输出 stopped；未知子命令退出 2。

## Capabilities
### New Capabilities
- `m1-node-runtime-cli`: 无头节点 CLI 入口与信号优雅停机。

## Impact
- 修改 `asend-cli/Cargo.toml`、`asend-cli/src/main.rs`；新增 `asend-cli/tests/node.rs`；更新 m1-node-runtime 任务/WORK/OpenSpec。
