# m0-4-streaming-io Specification

## Purpose
TBD - created by archiving change m0-4-streaming-io. Update Purpose after archive.
## Requirements
### Requirement: 流式文件摘要
`blake3_file` MUST 以固定缓冲流式读取并返回文件大小与 BLAKE3 摘要；文件传输发送端与接收端最终摘要 MUST 使用流式读取；源文件大小与清单不符 MUST 拒绝。

#### Scenario: 多缓冲文件摘要一致
- **WHEN** 对大于摘要缓冲的文件计算 `blake3_file`
- **THEN** 返回大小与摘要与一次性内存计算一致；空文件返回空摘要；缺失文件返回 IO 错误

### Requirement: 按块流式发送
发送端 MUST 仅按当前块读取源文件并校验块摘要；不得整文件读入内存；多块文件经调度传输 MUST 内容一致且最终 SAVED。

#### Scenario: 多块文件端到端
- **WHEN** 发送 150,000 字节文件（16,384 字节块）经 scheduled 传输
- **THEN** 输出逐字节一致且状态 SAVED

