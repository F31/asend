# m0-3-files-wire Specification

## Purpose
TBD - created by archiving change m0-3-files-wire. Update Purpose after archive.
## Requirements
### Requirement: 文件帧严格编解码
系统 MUST 严格编解码 Frame 20～34 的 Offer/Manifest/Entry/Accept/Reject/Open/Block/Resume/ResumeState/Commit/Saved/Cancel/Status/DataEnd/DataReady/State；Manifest 内 repeated bytes entries MUST 逐条按 Entry schema 递归校验；控制帧保持 65536 上限，数据通道帧上限 4 MiB+1024。

#### Scenario: 帧往返与嵌套负例
- **WHEN** 15 种文件帧经编码/帧解码/消息解码往返，Manifest 嵌套 Entry 缺失必填字段
- **THEN** 合法帧逐字段相等且帧号正确，畸形嵌套 Entry 被拒绝

### Requirement: 数据通道与一次性票据
D 通道 MUST 使用 ALPN `asend-data/1` 的 TLS 1.3 双向认证，仅承载 OPEN/BLOCK/DATA_END；首帧 MUST 为 OPEN，核对 transfer_id/route_epoch 并原子消费 32 字节一次性票据（60 秒过期、三次失败作废）；超时/重放/非首帧 OPEN 拒绝；大块（>65536）可传输并应用。

#### Scenario: 票据重放与过期
- **WHEN** 已消费票据在新 D 连接重放或票据在 60 秒后使用
- **THEN** 拒绝且不打开写入

#### Scenario: D 通道大块端到端
- **WHEN** 70000 字节块经 OPEN→BLOCK→DATA_END 发送到 FileManager
- **THEN** 进入 READY，提交发布后输出文件内容一致

