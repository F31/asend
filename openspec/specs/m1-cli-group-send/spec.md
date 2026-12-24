# m1-cli-group-send Specification

## Purpose
TBD - created by archiving change m1-cli-group-send. Update Purpose after archive.
## Requirements
### Requirement: CLI 固定群发送
`asend-cli send-group` MUST 使用带外 conversation_id/成员/端点键构造 FixedGroup，逐端分发 Envelope 并输出 delivered/offline/failed 计数；failed 非空 MUST 退出1；缺参/非法 MUST 退出2。

#### Scenario: 单成员群发送
- **WHEN** 已信任发送者的 node 运行，send-group 指定该成员地址/端点/键发送文本
- **THEN** 退出0，输出 delivered=1 offline=0 failed=0，节点收到并入库 Envelope 且回执

