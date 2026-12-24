## Context
CHECK 仍同步执行摘要，但需持久化开始时间并在超时后暂停；网络层可把 D 结束与校验拆分并配置 check 超时。

## Goals / Non-Goals
**Goals:** begin/complete_check 状态机；60s 默认超时；超时 Paused/CheckTimeout；接收使用配置；旧 API 兼容。
**Non-Goals:** 真正后台/阻塞线程异步校验、CHECK 期间控制面并发处理、COMMITTING 超时保护、正式基准/双机。

## Decisions
1. begin_check 校验 epoch/Writing/confirmed 完整性并写 Check+started；complete_check 校验 Check、前后超时、计算摘要并写 Ready+computed digest。
2. data_end 复用 begin+complete(60s)；receive 使用 deferred_end 后在 D drop 后执行 begin/complete(timeouts.check)；失败发送 STATE reason。
