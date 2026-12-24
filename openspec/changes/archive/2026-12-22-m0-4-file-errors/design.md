## Context
失败原因在 FileError 中已规范化为 OUT_OF_ORDER/BLOCK_HASH_MISMATCH/MISSING_BLOCK/ID_CONFLICT 等文本（Display）；协议 STATE 帧含 reason 字段。

## Goals / Non-Goals
**Goals:** 数据错误时通过 C 回 STATE(PAUSED, reason, route_epoch)；任务状态保持/转 PAUSED；D 连接仍关闭；等待 RESUME 行为保持。
**Non-Goals:** 票据失败/OPEN 错误的 STATE 上报、REJECT 帧、error frame 新协议帧、三次摘要错误终止、RESUME 重放。

## Decisions
1. 在数据循环 Err(e) 分支保持 `mgr.pause_on_disconnect` 后，构造 State { transfer_id, state: "PAUSED", route_epoch: epoch, reason: Some(e.to_string()), failed_file_id: None } 经控制发送；随后 break 内层循环等待新 D/RESUME。
2. 保留错误文本（FileError Display）不新造协议码；STATE 超时/失败按控制发送错误返回。
