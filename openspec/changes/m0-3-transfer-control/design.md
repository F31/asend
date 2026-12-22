## Context
P06～P09 文件流程 + M0.3 核心 FileManager + M0.3b 帧与 D 通道。本卡串联控制面与数据面。

## Goals / Non-Goals
**Goals:** Offer/Manifest 分页→Accept→D 通道分块→DATA_END/DATA_READY→Commit/SAVED 端到端；接收端严格清单/摘要/屏障校验与原子发布；回环验证。
**Non-Goals:** RESUME/STATUS/CANCEL/REJECT/STATE 控制面编排、错误帧回执、超时/断开自动迁移、分页字节预算、D 背压、双机/断电/Windows/NFC。

## Decisions
1. 控制面复用 asend/1 BusinessConnection（file_v1/route_epoch 能力）；数据面独立 asend-data/1 DataChannel。
2. 发送方按 50 条/页分页 Manifest；接收方按 page 顺序收集并重建 FileManifest 校验 manifest_id/total_bytes。
3. 接收方 commit_prepare→publish_rename→commit_finish 后才发 Saved；发送方校验 Saved 四字段。
