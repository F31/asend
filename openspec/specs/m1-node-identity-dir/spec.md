# m1-node-identity-dir Specification

## Purpose
TBD - created by archiving change m1-node-identity-dir. Update Purpose after archive.
## Requirements
### Requirement: node 身份目录
`asend-cli node --data-dir DIR` MUST 在 DIR 无 id 文件时生成并安全保存身份，已有完整身份时复用，仅存在部分文件时 MUST 失败退出 1 且不覆盖；ready 行 MUST 输出公开 endpoint 64位hex且不泄露密钥。

#### Scenario: 重启复用身份
- **WHEN** 两次以同一空目录启动 node 并发送 SIGTERM
- **THEN** 两次 ready endpoint 相同，cert.der/key.pk8 存在且 key 权限0600

#### Scenario: 半身份目录
- **WHEN** DIR 仅存在 cert.der 时启动 node
- **THEN** stderr 含 identity failed 且退出1，不生成 key.pk8

