## Context
发送端每个控制接收都直接 await，缺少超时；测试需要可控短超时。

## Goals / Non-Goals
**Goals:** ACCEPT/恢复回复/恢复ACCEPT/DATA_READY/SAVED 有界等待；超时错误可区分；默认兼容已有调用。
**Non-Goals:** REJECT 帧、CHECK 异步 60s、等待 D OPEN 超时、COMMITTING 本地阶段超时/超时后自动重试、正式基准/双机。

## Decisions
1. 内部 `receive_control_timeout` 包装 tokio timeout，返回 Io("{label} timeout")。
2. `send_file_transfer_io`/`resume_file_transfer_io` 接收 `TransferTimeouts`；公共默认入口传入默认值，新增 direct/scheduled `_with_timeouts` 变体。
