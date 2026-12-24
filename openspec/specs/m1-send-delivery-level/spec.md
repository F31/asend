# m1-send-delivery-level Specification

## Purpose
TBD - created by archiving change m1-send-delivery-level. Update Purpose after archive.
## Requirements
### Requirement: CLI send 等级选择
`asend-cli send` MUST 支持 `--delivery 2|3`（默认3，其他值退出2）；等级2 MUST 期望 Receipt result=1 且本地状态 Accepted 并输出 `state=accepted`；等级3 MUST 期望 result=2 且 Delivered 输出 `state=delivered`。

#### Scenario: 等级2发送
- **WHEN** 向运行节点发送 `--delivery 2` 文本 Envelope
- **THEN** 退出0，输出 result=1/state=accepted，节点入库 count=3，客户端 outbound 状态 Accepted 且 receipt_result=1

