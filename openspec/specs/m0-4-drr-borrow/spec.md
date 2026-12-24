# m0-4-drr-borrow Specification

## Purpose
TBD - created by archiving change m0-4-drr-borrow. Update Purpose after archive.
## Requirements
### Requirement: DRR 未用份额借用与余额上限
DRR 补额 MUST 将空优先级名义权重借给活跃优先级，全部活跃时保持 8/4/2/1；余额 MUST 不超过 65536 字节。

#### Scenario: 仅 P2 与 P4 活跃
- **WHEN** 同一端点队列有 5 个 P2 块与 1 个 P4 块并取 6 项
- **THEN** 先服务 5 个 P2 再服务 P4（P2 借用空 P1/P3 份额）

