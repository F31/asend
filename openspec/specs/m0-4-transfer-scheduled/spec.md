# m0-4-transfer-scheduled Specification

## Purpose
TBD - created by archiving change m0-4-transfer-scheduled. Update Purpose after archive.
## Requirements
### Requirement: 文件传输调度器接口
文件传输 MUST 提供经调度器发送的发送、恢复与接收接口；控制消息 MUST 进入业务调度队列，OPEN/BLOCK/DATA_END MUST 进入数据调度队列；泵送后 MUST 复检生命周期与撤权；完成后队列、在途与文件槽额度 MUST 归零。

#### Scenario: 调度路径端到端传输
- **WHEN** 收发双方使用 scheduled 接口与独立 TrafficScheduler 完成 10,000 字节文件传输
- **THEN** 文件内容逐字节一致且状态 SAVED；双方队列项/在途/当前额度归零，峰值应用项与 Tx 槽 ≥1

### Requirement: 驱动错误清理
调度驱动发送失败时 MUST 完成批次内剩余工作并释放额度，再返回首个错误。

#### Scenario: 批次错误后额度归零
- **WHEN** 批次中某项发送失败
- **THEN** 剩余项依次 complete，在途与额度不泄漏

