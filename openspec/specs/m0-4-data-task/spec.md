# m0-4-data-task Specification

## Purpose
TBD - created by archiving change m0-4-data-task. Update Purpose after archive.
## Requirements
### Requirement: DataChannel 双工任务
`DataDuplex` MUST 并发执行入站接收与出站发送；出站 MUST 经调度器分类入队并端点泵送；写任务 MUST 定时泵送共享调度器当前端点数据并采样压力；shutdown MUST 结束任务。

#### Scenario: 外部调度与命令 BLOCK 并发
- **WHEN** 向共享调度器提交外部 BLOCK 并同时经 DataDuplex::send 发送另一 BLOCK
- **THEN** 对端收到两者且内容一致，本端收到对端 BLOCK；队列/在途/tx 槽归零，峰值 tx≥1；shutdown 后任务退出

