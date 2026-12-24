## Context
CLI 接受循环用 JoinSet 保存连接任务，原关机直接 abort_all；RuntimeConfig.shutdown_timeout 已存在。

## Goals / Non-Goals
**Goals:** watch 通知连接任务退出；限时等待排空；超时 abort 兜底；信号后打印 draining；客户端观察到连接关闭；保持绑定保存与143退出。
**Non-Goals:** 会话内完成未处理消息/文件事务/发送最后 Receipt、连接优雅关闭协议握手、背压、指标、配对流程、双机验收。

## Decisions
1. `tokio::sync::watch` 用作停机广播，连接任务 select `changed()` 与 receive；发送 true 后任务立即结束并 drop TLS 连接。
2. 排空等待复用配置 shutdown_timeout；超时后 abort_all 再 join 清空，避免卡死。
3. 打印 draining 仅为可观测标记，不记录对端/消息内容。
