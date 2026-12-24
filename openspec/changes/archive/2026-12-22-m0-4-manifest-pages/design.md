## Context
`MANIFEST_PAGE_ENTRIES=50`，但每页编码后可能超过 65,536 字节。

## Goals / Non-Goals
**Goals:** 每页 1～50 条且帧长不超过控制帧上限；不跨页拆条；页顺序与 last 语义保持。
**Non-Goals:** 2 MiB 全局清单处理缓冲额度、接收端流式清单索引、独立预算回收、正式基准/双机。

## Decisions
1. `manifest_pages` 贪心累加条目，编码测量 `Message::Manifest` 帧长（上限放开后测量再与 `MAX_CONTROL_FRAME` 比较），超过即把末条移入下一页；单条超限返回 `InvalidManifest`。
2. 发送端保持 page 从 0 连续、仅末页 last=1。
