# m1-node-drain Specification

## Purpose
TBD - created by archiving change m1-node-drain. Update Purpose after archive.
## Requirements
### Requirement: node 停机排空
node 收到停机信号 MUST 通知已接受会话结束并在 shutdown_timeout 内等待任务退出；MUST 打印 `asend-node draining connections`；超时 MUST abort 剩余任务；之后 MUST 保存绑定、输出 stopped 并保持原退出码。

#### Scenario: 连接保持时停机
- **WHEN** 已批准客户端保持会话连接，节点收到 SIGTERM
- **THEN** 输出 draining connections，客户端 receive 失败表示连接关闭，节点退出143并输出 stopped

