# m0-4-mdns-permission Specification

## Purpose
TBD - created by archiving change m0-4-mdns-permission. Update Purpose after archive.
## Requirements
### Requirement: mDNS 网卡授权与已知答案查询
mDNS 后端 MUST 提供显式接口权限判定，Denied 时 MUST 返回 UnauthorizedInterface 且不创建/发布；MUST 暴露 5353 端口与 224.0.0.251 常量及 IPv4/IPv6 组播加入方法；查询 MUST 支持编码 PTR 已知答案并保留问题列表。

#### Scenario: 未授权接口拒绝
- **WHEN** 以 InterfacePermission::Denied 构造 UDP mDNS 后端
- **THEN** 返回 UnauthorizedInterface

#### Scenario: 已知答案查询
- **WHEN** 编码一个带一条 PTR 已知答案的 T 服务查询
- **THEN** DNS 头 QDCOUNT=1、ANCOUNT=1，问题名可被解析

