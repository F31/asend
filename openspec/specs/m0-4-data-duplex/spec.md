# m0-4-data-duplex Specification

## Purpose
TBD - created by archiving change m0-4-data-duplex. Update Purpose after archive.
## Requirements
### Requirement: DataChannel 双工拆分
DataChannel MUST 支持 `into_split` 返回可独立并发使用的读/写半部；原 send/receive 与方法 API MUST 保持兼容；拆分后读写 MUST 并发工作。

#### Scenario: 双向并发收发
- **WHEN** 两端分别拆分并同时发送一个 BLOCK、接收对端 BLOCK
- **THEN** 双方各自收到对端的 BLOCK 且内容一致

### Requirement: 可配置且帧级可恢复的读超时
DataChannel 读超时 MUST 可配置；读操作超时后 MUST 保留已读取的部分帧字节，连接 MUST 可用于后续接收。

#### Scenario: 空闲超时后继续接收
- **WHEN** 读超时设为 30ms 后空闲触发超时，随后对端发送 BLOCK
- **THEN** 第一次接收返回读超时错误，第二次接收成功得到该 BLOCK

