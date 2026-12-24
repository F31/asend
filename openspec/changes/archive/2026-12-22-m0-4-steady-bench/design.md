## Context
单轮 1 GiB/10000 消息约 9.5s；64 轮覆盖约 10 分钟连续运行，每轮重建身份/临时目录/SQLite/TLS。

## Goals / Non-Goals
**Goals:** 连续 64 轮无失败；周期 VmRSS 采样趋势；记录每轮延迟/资源统计。
**Non-Goals:** 跨机/慢盘/断电/Windows/NFC/K06/独立实现/M0 复核；正式平台验收。
