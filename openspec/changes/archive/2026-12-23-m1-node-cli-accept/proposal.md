## Why

NodeRuntime 已能接受已批准业务连接，但 CLI 没有主体/信任配置和接受循环，节点仍不能以无头方式服务批准对端。

## What Changes

- `asend-cli node` 增 `--domain HEX`、`--peer HEX`（各16字节，必须成对且与 --data-dir/--listen 同用）与可重复 `--trust DOMAIN:PEER:ENDPOINT`（16/16/32字节）；--trust 需主体配置。
- 接受模式启动时用注册 pending 后 activate 构造信任绑定，BusinessConfig 启用基础能力 envelope/durable_receipt；ready 行追加 `accept=on trusted=N`；select 等待信号与 accept_one，握手成功打印 `asend-node accepted peer=<64hex>`，失败打印 accept failed 并继续。
- 测试：先跑身份生成获稳定 endpoint，再以 --data-dir/--listen/--domain/--peer/--trust 启动，客户端 connect_business 完成 TLS/Hello/AGREE，节点打印 accepted peer；SIGTERM 退出143。非法 domain/trust/peer 退出2。

## Capabilities
### New Capabilities
- `m1-node-cli-accept`: 无头 node 信任配置与业务接受。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
