# strict-wire-codec Specification

## Purpose
TBD - created by archiving change m0-1-proof-loop. Update Purpose after archive.
## Requirements
### Requirement: 严格帧长度与原始 wire 校验
协议解码入口 MUST 对每个输入帧先读取 4 字节无符号大端长度，再在分配缓冲区前校验长度上限与最小长度；控制/配对帧长度 MUST 落在 1～65,536 字节（协商后取双方较小值）；MUST 在解码 Protobuf 前完成原始 wire 校验，包括字段号 0、超 29 位、保留段 190～199 与 19000～19999、错误 wire type、重复单值、缺省必填单值、uint32 越界；MUST NOT 以样本 ID、固定字节白名单或 accept 分支决定结果。

#### Scenario: 全部契约向量经真实入口
- **WHEN** 测试逐条把 `wire.json` 的十六进制输入送入生产解码入口
- **THEN** 每条结果与 `accept` 一致（ping、zero、unknown、credit 接受；absent、duplicate、wrong_wire、reserved、bad_type、twice、uint32、truncated 拒绝），并记录判定 ID 与原因

#### Scenario: 显式零值与未知字段
- **WHEN** 单值字段以显式零编码出现，或出现合法未知字段（wire 0/1/2/5）
- **THEN** 显式零按存在处理，未知字段被安全跳过，缺省冒充零或未知关键字段导致拒绝

#### Scenario: 超限与非完整输入
- **WHEN** 长度前缀声明超过上限、输入截断、或一帧被拆分到多次读取
- **THEN** 超限在任何大缓冲分配前拒绝，半帧不进入业务，分片输入最终还原且连续两帧均产生完整对象、零残余

#### Scenario: 负例无副作用
- **WHEN** 任一负例被拒绝
- **THEN** 不产生持久化写入、状态迁移或网络发送

