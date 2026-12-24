# m1-desktop-helper Specification

## Purpose
TBD - created by archiving change m1-desktop-helper. Update Purpose after archive.
## Requirements
### Requirement: 桌面辅助流程原型
`asend-desktop --data-dir DIR` MUST 显式启动并输出只读脱敏快照元数据；MUST NOT 输出消息正文；db 缺失/打开失败 MUST 退出1且不创建空库；非法参数 MUST 退出2。

#### Scenario: 只读快照辅助流程
- **WHEN** data-dir 中存在 Queued 投递并以 --data-dir 启动 asend-desktop
- **THEN** 退出0，输出 snapshot 计数与 delivery message/state/result/endpoint/target 元数据且不含正文

#### Scenario: 无数据库/非法参数
- **WHEN** 空目录或未知参数启动
- **THEN** 空目录退出1含 db not found；未知参数退出2

