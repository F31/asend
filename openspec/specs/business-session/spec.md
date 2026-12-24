# business-session Specification

## Purpose
TBD - created by archiving change m0-1-proof-loop. Update Purpose after archive.
## Requirements
### Requirement: 指定地址业务重连
配对激活后业务 MUST 使用 ALPN `asend/1` 的 TLS 1.3 双向证书连接到固定指定地址；MUST 先完成 HELLO/AGREE 能力协商再接收或发送业务；C 控制帧与 M 消息帧 MUST 共享同一 T 连接，D 文件数据不在此阶段实现；MUST NOT 用三条并行 TCP 替代。

#### Scenario: 缺必需能力或错误入口
- **WHEN** 对端缺少必需能力、连入配对/数据 ALPN 或使用未登记入口
- **THEN** 握手或投递明确失败，不发送正文，不自动降级或改投

#### Scenario: 同名异端点
- **WHEN** 连接声明的名称相同但端点或证书身份不同
- **THEN** 拒绝建立业务信任，不覆盖既有绑定

#### Scenario: 握手中止与未启用提供方
- **WHEN** 握手被中止，或某传输提供方未启用
- **THEN** 释放连接资源且不投递；未启用提供方不监听端口，不静默改投其他提供方

