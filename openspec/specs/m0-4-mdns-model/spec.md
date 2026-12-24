# m0-4-mdns-model Specification

## Purpose
TBD - created by archiving change m0-4-mdns-model. Update Purpose after archive.
## Requirements
### Requirement: mDNS 记录模型与委托边界
系统 MUST 提供 T/Q DNS-SD 服务名、32 位小写十六进制随机实例标签、T 空 TXT 与 Q 唯一 q=q1 校验、TTL 不超过 90 秒且按接口/地址/scope/端口/承载去重的缓存、接口移除；MUST 通过后端 trait 委托注册/撤销，并阻止同接口/类型/标签重复注册。

#### Scenario: TXT 与标签校验
- **WHEN** 构造 Q 缺失/重复 q 键或 T 非空 TXT，或传入大写/短/全零实例标签
- **THEN** 返回对应 BadTxt/BadLabel 错误

#### Scenario: 缓存上限与去重
- **WHEN** 添加 TTL 600 秒记录并在 89/90 秒查询，再添加不同接口或 IPv6 scope 记录
- **THEN** 89 秒仍在、90 秒过期；不同接口/scope 分别保留，remove_interface 只移除对应接口

#### Scenario: 重复注册保护
- **WHEN** 对同一接口/类型/标签重复 register
- **THEN** 返回 DuplicateRegistration 且后端只登记一次；unregister 后可重新登记

