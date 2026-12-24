## Context
接收端发 ACCEPT 后进入 ARMED，等待 D 连接 OPEN 后才进入 WRITING。控制通道应能在此期间处理 STATUS/CANCEL。

## Goals / Non-Goals
**Goals:** 等待 D 时并发处理 STATUS/CANCEL；不丢弃 accept 进度；CANCEL 立即生效；业务控制写帧 flush。
**Non-Goals:** WRITING 期间并发控制选择、30s/60s 状态机超时器、RESUME 重放、D accept 取消后的连接清理策略。

## Decisions
1. `tokio::pin!` 保存 `DataChannel::accept` future，内层循环 `select! { biased; control => ..., accept => ... }`；控制帧到达后继续轮询同一 accept future，不重新 accept。
2. accept 分支优先，避免 D 已就绪时先回 STATUS(ARMED) 而延后处理已到达的 D；无 D 时控制帧照常处理。
3. 业务 `write_frame` 在 `write_all` 后执行 `flush`（同一超时预算内），防止后续立即关闭导致尾帧丢失。
