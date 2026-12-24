# m0-4-data-fair Specification

## Purpose
TBD - created by archiving change m0-4-data-fair. Update Purpose after archive.
## Requirements
### Requirement: D 队列端点轮转
全局 D 取批 MUST 在各端点间轮转，不得连续选择与上次相同的端点，除非无其他端点可运行；端点定向取批 MUST 保持只返回该端点项。

#### Scenario: A 两项 B 一项
- **WHEN** 全局 D 队列含 A、A、B 三个块并一次取 3 项
- **THEN** 返回顺序端点为 A、B、A

