# m0-4-discovery-jitter Specification

## Purpose
TBD - created by archiving change m0-4-discovery-jitter. Update Purpose after archive.
## Requirements
### Requirement: 主动发现随机抖动
DiscoveryCadence 随机入口 MUST 生成 0～5 秒抖动并使下一次到期位于 30～35 秒区间；getrandom 失败 MUST 返回错误。

#### Scenario: 随机启动、续排与重启
- **WHEN** 调用 start_random、on_sent_random、restart_random
- **THEN** 35 秒时必到期、29 秒时未到期；续排结果位于发送后 30～35 秒；抖动映射边界 5000→5000ms

