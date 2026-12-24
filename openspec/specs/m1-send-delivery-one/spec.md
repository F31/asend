# m1-send-delivery-one Specification

## Purpose
TBD - created by archiving change m1-send-delivery-one. Update Purpose after archive.
## Requirements
### Requirement: 等级1本地写完成
`asend-cli send --delivery 1` MUST 发送 Envelope 后不等待成功 Receipt，并将已有等级1 outbound 记录转为 LOCAL_WRITE；MUST 输出 `result=none endpoint=<hex> state=local_write`；MUST 持久化 receipt_result=None。

#### Scenario: 等级1发送
- **WHEN** 向运行节点发送 `--delivery 1` 文本 Envelope
- **THEN** 退出0，节点入库 count=4 且 receipt=false，客户端 outbound 状态 LocalWrite 且 receipt_result=None，输出含 state=local_write

