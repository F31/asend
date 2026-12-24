# m1-send-retry Specification

## Purpose
TBD - created by archiving change m1-send-retry. Update Purpose after archive.
## Requirements
### Requirement: CLI send 有限重试
`asend-cli send` MUST 支持 `--retries N`（0..=100）与 `--retry-delay-ms N`；总尝试次数 MUST 为 N+1；失败尝试 MUST 输出含 `attempt=i/total` 的错误；全部失败 MUST 退出1且 outbound 保持 Queued；非法 retries MUST 退出2。

#### Scenario: 连接拒绝三次尝试
- **WHEN** send 指向已关闭端口并使用 `--retries 2 --retry-delay-ms 1`
- **THEN** 退出1，stderr 含 connect failed attempt=1/3 与 attempt=3/3，客户端 outbound 状态 Queued

