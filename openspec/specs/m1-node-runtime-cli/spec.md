# m1-node-runtime-cli Specification

## Purpose
TBD - created by archiving change m1-node-runtime-cli. Update Purpose after archive.
## Requirements
### Requirement: 无头 node CLI 入口
`asend-cli node` MUST 启动共享核心运行时、在信号监听就绪后输出 `asend-node ready` 且显示 extensions/public/uploads=false；收到停机信号 MUST 调用 shutdown 输出 stopped 报告并以平台退出码退出；未知/缺失子命令 MUST 输出 usage 到 stderr 并退出 2。

#### Scenario: SIGTERM 优雅停机
- **WHEN** 启动 `asend-cli node` 并在看到 ready 行后发送 SIGTERM
- **THEN** 进程输出 stopped 报告并以 143 退出

#### Scenario: 未知子命令
- **WHEN** 运行 `asend-cli unknown`
- **THEN** stderr 包含 usage 且退出码为 2

