# m1-cli-pair Specification

## Purpose
TBD - created by archiving change m1-cli-pair. Update Purpose after archive.
## Requirements
### Requirement: CLI 配对码交换
`asend-cli pair` MUST 支持 --listen 或 --addr 二选一及 --data-dir/--domain/--peer；缺参/参数非法 MUST 退出2；双方 MUST 通过 stdin 交换 PairCode 并在确认后各自保存 pending 绑定到 bindings.json；MUST 输出 confirmed peer=<hex> bindings=N。

#### Scenario: 两个 CLI 配对
- **WHEN** 服务端以 --listen 启动并输出本地地址与本地 code，客户端以 --addr 连接并双方通过 stdin 提供对方 code
- **THEN** 两进程均退出0，输出 confirmed peer 与 bindings=1，双方 bindings.json 中对方 endpoint 状态为 Pending

