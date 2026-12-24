# m1-console-boundary Specification

## Purpose
TBD - created by archiving change m1-console-boundary. Update Purpose after archive.
## Requirements
### Requirement: console 失败边界
`console` 打开损坏数据库 MUST 退出1、stderr 含 `asend-console failed`、stdout 为空且不改写原文件；未知参数 MUST 输出 usage 并退出2。

#### Scenario: 损坏数据库与未知参数
- **WHEN** messages.db 非 SQLite 或传入未知参数
- **THEN** 损坏库退出1且原字节不变；未知参数退出2并含 usage

