## Why

node 停机原先直接 abort 连接任务；需要先通知会话退出、等待至多 shutdown_timeout，再保存绑定并退出，减少粗暴中断。

## What Changes

- 接受模式创建 watch 停机信号；每连接任务 select 监听该信号与 receive，收到停机即结束会话关闭连接。
- 主循环收到 OS 信号后发送停机通知、打印 `asend-node draining connections`，在 shutdown_timeout 内等待 JoinSet 排空；超时则 abort_all 并清空；之后保存绑定并继续既有停机输出/退出码。
- 测试扩展：重启节点保持客户端连接时发送 SIGTERM，断言输出含 draining connections、客户端 receive 报连接结束、随后仍退出143并输出 stopped。

## Capabilities
### New Capabilities
- `m1-node-drain`: node 停机会话排空。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
