## Context
BindingStore 可 Clone；MessageStore 自带 Mutex 但 exchange 阶段不需要访问存储；connect_business 会激活克隆 binding。

## Goals / Non-Goals
**Goals:** 目标连接/收发并发；结果顺序与既有语义保持；绑定在主 store 顺序激活并写deliveries。
**Non-Goals:** 无界并发限制/信号量、共享 BindingStore 并发变更合并、批量事务写 receipts、正式基准/双机。

## Decisions
1. 每个在线目标 spawn JoinSet 任务，携带克隆 bindings、policy、identity、config、envelope 与可选 scheduler/key（预校验端点键）。
2. 任务返回 TargetOutcome Offline/Failed/Connected(Option<Message>) 与 idx；主循环等待全部后按 idx 顺序处理，调用 activate_after_agree/begin_attempt/apply_receipt 或 mark_unknown。
3. 结果顺序与既有串行实现一致；离线/连接失败不写 deliveries。
