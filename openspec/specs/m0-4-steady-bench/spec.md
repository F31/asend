# m0-4-steady-bench Specification

## Purpose
TBD - created by archiving change m0-4-steady-bench. Update Purpose after archive.
## Requirements
### Requirement: 约 10 分钟稳态回环
基准 MUST 连续运行 64 轮 1 GiB/10000 消息并周期采样 VmRSS，全部轮次文件与消息失败为 0，记录延迟分位与 RSS HWM。

#### Scenario: 64 轮稳态运行
- **WHEN** 执行 m0-accept 64 轮 1GiB/10000 消息/4MiB 块/1000ms 采样
- **THEN** failures=0，输出 520 个 RSS 样本，记录每轮 P50/P95/P99、max、HWM 与峰值槽

