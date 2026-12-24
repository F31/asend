# m0-4-mdns-multicast Specification

## Purpose
TBD - created by archiving change m0-4-mdns-multicast. Update Purpose after archive.
## Requirements
### Requirement: mDNS 组播绑定辅助
系统 MUST 提供 bind_multicast_v4 绑定 0.0.0.0:5353 并加入 224.0.0.251，MUST 提供可注入 bind/group/接口的 bind_multicast_v4_on 与 local_addr；未授权接口 MUST 返回 UnauthorizedInterface 而不创建 socket。

#### Scenario: 环回组播加入
- **WHEN** 在 127.0.0.1:0 以 Granted 调用 bind_multicast_v4_on(224.0.0.251, 127.0.0.1)
- **THEN** 返回后端且 local_addr 为 127.0.0.1 非零端口；Denied 返回 UnauthorizedInterface

