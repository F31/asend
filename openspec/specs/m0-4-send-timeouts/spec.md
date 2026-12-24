# m0-4-send-timeouts Specification

## Purpose
TBD - created by archiving change m0-4-send-timeouts. Update Purpose after archive.
## Requirements
### Requirement: 发送端控制等待超时
发送端等待 ACCEPT、恢复回复、恢复 ACCEPT MUST 受清单/恢复超时限制；等待 DATA_READY 与 SAVED MUST 受 READY 超时限制；超时 MUST 返回含 timeout 的 Io 错误而非无限等待。

#### Scenario: 接收方不回 ACCEPT
- **WHEN** 接收方读取 OFFER/MANIFEST 后不发送 ACCEPT 且发送端配置短 manifest_page 超时
- **THEN** 发送端在超时后返回 accept timeout 错误

