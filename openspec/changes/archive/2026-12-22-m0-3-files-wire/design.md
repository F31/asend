## Context

P06～P09 定义文件帧与 D 通道；M0.3 核心 FileManager 已就绪。本卡接入严格文件帧与 `asend-data/1` 数据面。

## Goals / Non-Goals
**Goals:** 文件帧严格编解码；D 通道首帧 OPEN/票据消费/块写入/DATA_END；大块帧上限；票据过期/重放/三失败作废。
**Non-Goals:** 控制面业务连接编排、RESUME/STATUS/CANCEL 竞态与超时器、背压槽位、双机/断电/Windows/NFC。

## Decisions
1. 增加带限长帧入口：控制帧 65536，D 帧 4MiB+1024；Manifest entries 递归按 Entry schema 解码。
2. FileManager 增加票据列与一次性消费；D 通道首帧 OPEN 校验 transfer_id/epoch/ticket 后调用 open_data。
3. DataChannel send/receive 只接受 D 类消息，30 秒读写超时，错误映射 FileError。

## Risks / Trade-offs
- 控制面尚未串联，不能宣称端到端文件邀请/提交完成。
- D 背压与多任务调度未做，后续按 M0.4 预算补充。
