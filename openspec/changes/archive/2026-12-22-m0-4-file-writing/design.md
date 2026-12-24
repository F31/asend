## Context
WRITING 循环当前仅 await `data.receive_and_apply`。DataReadHalf 的缓冲读是帧级可取消/可恢复的；控制通道 `receive_control` 同样缓冲可恢复。

## Goals / Non-Goals
**Goals:** WRITING 同时处理 STATUS/CANCEL；数据优先避免丢失已完整到达块；取消立即生效；保持 CHECK/READY 现有控制处理。
**Non-Goals:** CHECK/READY 60s 超时器、MANIFEST 30s 超时、错误帧/REJECT 发送、RESUME 重放、D accept 取消清理。

## Decisions
1. 数据循环每次 `select! { biased; result = data.receive_and_apply(...) => break result, msg = receive_control(control) => handle }`；数据分支优先，控制分支返回后重新发起数据接收（缓冲保留已读字节）。
2. STATUS 调用 `reply_status` 后继续循环；CANCEL 调用 `mgr.cancel`、发送 `STATE(CANCELLED)` 并返回 `InvalidState`。
3. 数据错误仍按原逻辑 `pause_on_disconnect` 后进入等待 RESUME；控制帧错误保持 InvalidState。
