# m1-node-envelope-reject Specification

## Purpose
TBD - created by archiving change m1-node-envelope-reject. Update Purpose after archive.
## Requirements
### Requirement: Envelope 拒绝与过期回执
node MUST 对可识别校验失败回执：Expired MUST result=4，非法字段/目标不符/ID冲突/不可变目标/配额/时钟不可信 MUST result=3；MUST 使用本地 endpoint 且不落库；MUST 打印不含正文的 `asend-node envelope rejected kind=<kind> result=<n>`；客户端收到后 outbound MUST 进入 Rejected 且 send 退出1。

#### Scenario: 目标不匹配被拒绝
- **WHEN** CLI send 以错误目标发送 Envelope 到已信任节点
- **THEN** 节点打印 envelope rejected kind=rejected result=3，send 退出1且 stderr 含 state Rejected，客户端该投递状态为 Rejected

