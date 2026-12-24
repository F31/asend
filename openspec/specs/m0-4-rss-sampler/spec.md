# m0-4-rss-sampler Specification

## Purpose
TBD - created by archiving change m0-4-rss-sampler. Update Purpose after archive.
## Requirements
### Requirement: 基准周期 RSS 采样
m0-accept MUST 支持 sample-ms 正数配置并每轮周期读取进程 VmRSS，轮末输出样本数、最小/最大/平均 KB，同时保留 rss_hwm_kb；采样任务 MUST 在轮结束时停止。

#### Scenario: 50ms 周期采样
- **WHEN** 运行 64 MiB/100 消息/1 轮并设置 --sample-ms 50
- **THEN** 输出 rss_samples>0、rss_min_kb/rss_max_kb/rss_avg_kb 与 rss_hwm_kb，退出码 0

