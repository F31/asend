# m1-node-revoke Specification

## Purpose
TBD - created by archiving change m1-node-revoke. Update Purpose after archive.
## Requirements
### Requirement: 启动信任撤销
`asend-cli node --revoke ENDPOINT` MUST 在启动时撤销该 endpoint 绑定并持久化；无效/缺失值或无主体配置 MUST 退出2；撤销后 ready trusted MUST 不包含该绑定；已撤销对端 MUST 无法完成 connect_business；重启不传 --revoke MUST 仍保持未信任。

#### Scenario: 撤销并重启保持
- **WHEN** 已信任客户端接入并保存绑定后，以 --revoke <client_endpoint> 启动再不带 --revoke 重启
- **THEN** 两次 ready trusted=0，撤销启动时原客户端 connect_business 失败

#### Scenario: 非法撤销参数
- **WHEN** --revoke 非64位hex
- **THEN** stderr 含 usage 并退出2

