# m0-4-discovery-cadence Specification

## Purpose
TBD - created by archiving change m0-4-discovery-cadence. Update Purpose after archive.
## Requirements
### Requirement: 主动发现轮询节奏
主动发现轮询 MUST 至少间隔 30 秒并支持 0～5 秒抖动；超过 5 秒抖动 MUST 拒绝；停止 MUST 不再到期；重启 MUST 从新时间起算 30 秒+抖动。

#### Scenario: 下界、抖动与停止重启
- **WHEN** 以 2 秒抖动启动，检查 31 秒与 32 秒，发送后以 5 秒抖动续排，再停止并重启
- **THEN** 31 秒未到期、32 秒到期；续排为发送后 35 秒；停止后永不到期；重启后按 30 秒+抖动重新到期

