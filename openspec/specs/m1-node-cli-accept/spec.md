# m1-node-cli-accept Specification

## Purpose
TBD - created by archiving change m1-node-cli-accept. Update Purpose after archive.
## Requirements
### Requirement: CLI 主体与信任接受
`asend-cli node` MUST 支持 --domain/--peer 成对配置及可重复 --trust DOMAIN:PEER:ENDPOINT；无效十六进制/缺失值/仅一端/缺 --data-dir 或 --listen/孤立 --trust MUST 退出2；接受模式 ready MUST 输出 accept=on trusted=N；批准 peer MUST 能完成 TLS/Hello/AGREE 且节点打印 accepted peer=<64hex>；SIGTERM MUST 继续退出143并输出 stopped。

#### Scenario: 已信任客户端接入
- **WHEN** 节点以身份目录、--listen 127.0.0.1:0、--domain/--peer 和匹配客户端 endpoint 的 --trust 启动，客户端用 pending 绑定 connect_business
- **THEN** 握手成功，节点输出 accepted peer=<client endpoint hex>，SIGTERM 后退出143

#### Scenario: 非法配置
- **WHEN** 仅给 --domain、非法 --trust 或非法 --peer
- **THEN** 输出 usage 到 stderr 并退出2

