# m1-node-accept Specification

## Purpose
TBD - created by archiving change m1-node-accept. Update Purpose after archive.
## Requirements
### Requirement: 运行时接受业务连接
NodeRuntime::accept_one MUST 在已绑定监听器时使用既有业务接受流程，仅允许有效绑定 peer 完成 TLS/Hello/AGREE 并激活绑定；未绑定监听器 MUST 返回错误；成功后 runtime shutdown MUST 正常关闭。

#### Scenario: 已批准 peer 完成握手
- **WHEN** 运行时监听环回端口且 server/client 各有对方 pending 绑定，client 发起 connect_business
- **THEN** 双方完成握手并激活对方绑定，peer endpoint 匹配，server shutdown 成功保存检查点

#### Scenario: 未绑定监听器
- **WHEN** 未调用 listen 的运行时调用 accept_one
- **THEN** 立即返回错误且不阻塞等待连接

