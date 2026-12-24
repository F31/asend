## Context
Tx 槽在发送块时预留，Rx 槽未使用；receive_open 直接 consume_ticket/open_data。

## Goals / Non-Goals
**Goals:** attach_load 后 RECEIVE OPEN 占用 1 个 Rx 槽，最多 4 槽；槽满在消费票据前返回；Drop 自动释放。
**Non-Goals:** 按文件大小计 Rx 字节、接收背压窗口/CREDIT、暂停恢复重新入轮、2 MiB 清单预算、正式基准/双机。

## Decisions
1. `RxFileSlot` 持有 Arc<LoadControl>，Drop 调 release_file_slot(Rx)。
2. 在 consume_ticket 前检查 Stopped/撤权并 try_acquire_file_slot(Rx, 1)，保证失败不消耗票据；open_data 失败时随对象释放槽。
