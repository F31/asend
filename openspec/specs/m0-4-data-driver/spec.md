# m0-4-data-driver Specification

## Purpose
TBD - created by archiving change m0-4-data-driver. Update Purpose after archive.
## Requirements
### Requirement: 消息分类与帧长计费
调度器 MUST 按 K05.13 将 Frame 分类为 P0（关键确认、流控、取消）、P2（常规控制/消息默认）或 P4（MANIFEST、D 数据）；入队字节 MUST 按实际编码帧长计算；D 帧 MUST 进入独立队列并占用 Tx 文件槽额度。

#### Scenario: 分类与额度归还
- **WHEN** 分别提交 Receipt/Cancel、Offer/Envelope、Manifest/OPEN/BLOCK/DATA_END
- **THEN** 分别进入控制 P0、应用 P2、数据 P4 队列；数据项占用 Tx 文件槽，完成、撤权或退出暂停后槽位归零

### Requirement: D 通道调度驱动
`pump_data_once` MUST 按 FIFO 从数据队列取批并写入真实 DataChannel；发送前 MUST 复检 Stopped 与撤权、Block 要求 Running；发送成功 MUST 归还槽位并计入发送数；批后 MUST 采样压力。

#### Scenario: 有序发送 OPEN/BLOCK/DATA_END
- **WHEN** 提交 OPEN、两个 BLOCK、DATA_END 并经真实 TLS 数据通道驱动
- **THEN** 对端按 OPEN、BLOCK、BLOCK、DATA_END 顺序收到且内容一致；队列、在途与 Tx 槽归零，峰值记录为 4

### Requirement: 周期压力采样
`PressureSampler` MUST 仅在采样间隔到达时调用压力采样，时钟回退时 MUST 不采样；连续三个高压力窗口 MUST 按 K05.5 晋升并降低并发。

#### Scenario: 间隔与三窗晋升
- **WHEN** 满端点队列下分别于 0ms、500ms（多次）、1s、2s 轮询
- **THEN** 仅 0ms、1s、2s 发生采样，2s 时晋升 L4 且并发 8→4

