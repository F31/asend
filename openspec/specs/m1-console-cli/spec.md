# m1-console-cli Specification

## Purpose
TBD - created by archiving change m1-console-cli. Update Purpose after archive.
## Requirements
### Requirement: 本地只读诊断 CLI
`asend-cli console --data-dir DIR` MUST 输出消息/投递/回执证据计数及每投递公开元数据，MUST NOT 输出消息正文；db 不存在/打开失败 MUST 退出1且不创建空库；缺参/非法 MUST 退出2。

#### Scenario: 诊断 Queued 投递
- **WHEN** data-dir 中存在一条 Queued outbound 记录并执行 console
- **THEN** 退出0，输出 console messages/deliveries/receipt_evidence 计数与该投递 message/state/result/endpoint/target 元数据且不含正文

#### Scenario: 无数据库
- **WHEN** data-dir 中无 messages.db
- **THEN** 退出1，stderr 含 db not found

