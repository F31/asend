# m1-node-listen Specification

## Purpose
TBD - created by archiving change m1-node-listen. Update Purpose after archive.
## Requirements
### Requirement: node 监听端口
`asend-cli node --listen ADDR` MUST 绑定给定 SocketAddr（端口0 MUST 使用临时端口）并在 ready 行输出实际 `listen=IP:PORT`；非法地址 MUST 退出2；绑定失败 MUST 退出1且不输出 ready；SIGTERM 优雅关闭 MUST 先关闭监听端口并使后续连接被拒。

#### Scenario: 绑定、可连接、停机关闭
- **WHEN** 以 `--listen 127.0.0.1:0` 启动 node，连接 ready 地址，再发送 SIGTERM
- **THEN** 连接成功；进程退出143并输出 stopped；之后连接失败

