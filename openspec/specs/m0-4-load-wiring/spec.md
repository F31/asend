# m0-4-load-wiring Specification

## Purpose
TBD - created by archiving change m0-4-load-wiring. Update Purpose after archive.
## Requirements
### Requirement: 发送路径接入过载与撤权
业务连接与数据通道 MUST 支持附加 `LoadControl`；发送前 MUST 检查退出生命周期与按目标撤权，应用帧/控制帧/文件块 MUST 预留对应额度并在写入后释放；退出开始后新应用帧与新文件块 MUST 返回 BUSY；单目标撤权 MUST 不影响其他目标。

#### Scenario: 混合回环中目标撤权与退出
- **WHEN** 20 条持久消息/5 控制样本与文件块并发发送，文件目标第 5 块后撤权，随后业务目标撤权并开始退出
- **THEN** 文件后续发送返回 Revoked 且授权写 0、接收端 PAUSED；业务后续 Envelope 返回 Revoked；退出后返回 Busy，保存检查点后 Stopped

### Requirement: 峰值额度观测
额度 MUST 记录控制/应用/文件槽/Tx/Rx/清单峰值，供混合回环报告；测得的观察值 MUST 明确标注为单次回环，不冒充正式 K09/K05.8/9 基准。

#### Scenario: 峰值快照
- **WHEN** 混合回环完成后读取 `peak_snapshot`
- **THEN** 应用/控制/文件槽峰值均 ≥1 且与实测路径一致

