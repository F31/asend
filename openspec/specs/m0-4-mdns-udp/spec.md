# m0-4-mdns-udp Specification

## Purpose
TBD - created by archiving change m0-4-mdns-udp. Update Purpose after archive.
## Requirements
### Requirement: UDP DNS-SD 后端
系统 MUST 提供 UDP DNS-SD 公告/查询后端：T 空 TXT、Q 唯一 q=q1；公告包含 PTR/SRV/TXT/A 或 AAAA；查询 T/Q 服务；解析响应生成候选并跳过 TTL0/无效标签/无效 TXT；卸载 MUST 发送 TTL0 goodbye；重复卸载 MUST 报错。

#### Scenario: Q 服务公告与浏览
- **WHEN** 后端在环回 socket 注册 Q 广告（q=q1）且另一后端浏览
- **THEN** 浏览返回 1 个候选，地址/端口/实例标签/TXT/类型与广告一致，TTL>0

#### Scenario: TXT 注册校验
- **WHEN** Q 广告缺少 q 键或 T 广告带非空 TXT
- **THEN** 注册返回 BadTxt 且不发送

