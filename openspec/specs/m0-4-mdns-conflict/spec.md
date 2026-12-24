# m0-4-mdns-conflict Specification

## Purpose
TBD - created by archiving change m0-4-mdns-conflict. Update Purpose after archive.
## Requirements
### Requirement: mDNS 实例冲突检测
提供冲突检查注册入口 MUST 在注册前查询服务并检测同实例标签但端口/地址不同的响应；检测到冲突 MUST 返回 Conflict 且不注册；不同标签 MUST 正常注册；重复注册/接口不符/非法广告 MUST 先被拒绝。

#### Scenario: 冲突拒绝与不同标签成功
- **WHEN** 已存在标签 L 端口7300的 T 实例，另一后端用标签 L 端口7301注册，再用另一标签注册
- **THEN** 首次返回 Conflict，不同标签注册成功

