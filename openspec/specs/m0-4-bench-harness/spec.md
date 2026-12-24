# m0-4-bench-harness Specification

## Purpose
TBD - created by archiving change m0-4-bench-harness. Update Purpose after archive.
## Requirements
### Requirement: 混合流量基准入口
`asend-bench m0-accept` MUST 支持文件字节数、消息数、轮数、块大小参数；每轮 MUST 并发执行 scheduled 文件传输与 Ping/Pong 消息延迟统计；输出 MUST 包含每轮文件耗时/状态、消息 P50/P95/P99/最大延迟与峰值资源；任何失败 MUST 使进程退出非 0。

#### Scenario: 本地冒烟混合负载
- **WHEN** 运行 `m0-accept --file-bytes 1048576 --messages 100 --rounds 1`
- **THEN** 输出一轮 M0_ROUND，文件成功、100 条消息全部成功、失败数为 0，退出码 0

