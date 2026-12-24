## Context
resume_file_transfer_io 对每条 ResumeState 使用 `timeouts.manifest_page`，没有整体截止时间。

## Goals / Non-Goals
**Goals:** RESUME_STATE 完整列表共享一个总时限；超时错误明确；不进入 ACCEPT/D OPEN。
**Non-Goals:** 关闭旧 C 的显式控制动作（超时返回错误由调用方处理）、恢复后暂停状态网络流程、人工确认 300s、CHECK 异步 60s、正式基准/双机。

## Decisions
1. 计算 `report_deadline = Instant::now() + timeouts.manifest_page`；每轮按剩余时间调用 receive_control_timeout；剩余为 0 返回 `Io("resume state timeout")`。
2. 半份列表在函数返回错误时随局部变量丢弃。
