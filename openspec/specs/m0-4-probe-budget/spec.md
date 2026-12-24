# m0-4-probe-budget Specification

## Purpose
TBD - created by archiving change m0-4-probe-budget. Update Purpose after archive.
## Requirements
### Requirement: 主动探测字节预算
单接口主动探测 MUST 每 60 秒最多 16 KiB（容量 16 KiB，线性补充）；超出预算 MUST 拒绝；每分钟补充后 MUST 可再次使用。

#### Scenario: 耗尽与一分钟补充
- **WHEN** 在同一时刻花费 16 KiB 后再花费 1 字节，过 60 秒再花费 16 KiB
- **THEN** 第二次拒绝；60 秒后 16 KiB 允许，之后 1 字节拒绝

