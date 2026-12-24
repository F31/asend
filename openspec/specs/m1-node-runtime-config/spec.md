# m1-node-runtime-config Specification

## Purpose
TBD - created by archiving change m1-node-runtime-config. Update Purpose after archive.
## Requirements
### Requirement: node CLI 运行参数
`asend-cli node` MUST 支持 `--concurrency N`、`--sample-ms N`、`--shutdown-ms N` 并在 ready 行回显；N 必须为正且并发不超100000；未知/缺失/零/非法参数 MUST 输出错误与 usage 到 stderr 并退出2；扩展/公网/上传开关 MUST 保持默认 false。

#### Scenario: 合法参数
- **WHEN** 以 `--concurrency 4 --sample-ms 10 --shutdown-ms 100` 启动 node 后发送 SIGTERM
- **THEN** ready 行含 concurrency=4/sample_ms=10/shutdown_ms=100，进程退出143并输出 stopped

#### Scenario: 非法参数
- **WHEN** 传入零值或未知 flag
- **THEN** stderr 包含 usage 且退出码2

