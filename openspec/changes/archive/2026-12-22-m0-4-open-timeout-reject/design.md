## Context
接收端外层等待 D 使用 select accept/control 无计时器；发送端只匹配 Accept。

## Goals / Non-Goals
**Goals:** ACCEPT 后无 D OPEN 有界等待并暂停；发送端获得 REJECT code。
**Non-Goals:** 接收端自动策略拒绝入口、CHECK 异步 60s、COMMITTING 本地阶段超时、正式基准/双机。

## Decisions
1. 为外层等待 D 加 pinned sleep(timeouts.ready)，超时调用 pause_on_disconnect 并返回 Io("open timeout")；Status/Cancel 分支保留。
2. `FileError::Rejected(String)`，Display 为 `REJECTED: {code}`；仅 transfer_id 匹配的 Reject 映射，其他保持 InvalidState；发送与恢复 ACCEPT 等待均处理。
