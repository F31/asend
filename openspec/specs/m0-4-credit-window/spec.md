# m0-4-credit-window Specification

## Purpose
TBD - created by archiving change m0-4-credit-window. Update Purpose after archive.
## Requirements
### Requirement: P11 累计 CREDIT 窗口
系统 MUST 按累计上界处理 CREDIT：等值忽略；回退忽略并计数异常；增长 MUST 不超过已消费字节加 65,536 且不得溢出，否则 MUST 返回 FLOW_ERROR 且保持旧上界；消费字节 MUST 不超过当前上界。

#### Scenario: 参考向量
- **WHEN** 依次应用 reference credit.json 的 5 个向量
- **THEN** 4 个返回预期上界，1 个返回 FLOW_ERROR 且旧上界保留

#### Scenario: 字节消费越窗
- **WHEN** 窗口上界 12 已消费 5 后尝试消费 14
- **THEN** 返回 FLOW_ERROR 且已消费字节保持 5

