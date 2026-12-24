## Context
核心已具备 scheduled 文件传输、BusinessDuplex、共享调度器与流式文件摘要；需要把这些组合成可重复的混合流量工作负载。

## Goals / Non-Goals
**Goals:** 参数化本地回环混合负载；并发文件与消息；真实 TLS；P50/P95/P99；峰值预算与可选 RSS HWM；可判失败。
**Non-Goals:** 双机网络编排、真实 10 GB/3 轮在此执行、外部压测进程、Windows RSS 采集、长稳态预热/冷却。

## Decisions
1. 每轮使用临时目录与独立身份/绑定/监听器；文件业务监听与消息业务监听分开，文件与消息并发执行。
2. 发送侧共享一个 LoadControl/TrafficScheduler，文件端点 [1;16] 与消息端点 [2;16] 隔离；接收侧独立 LoadControl。
3. 文件使用 `send_file_transfer_scheduled`/`receive_file_transfer_scheduled`，消息使用 `BusinessDuplex` Ping/Pong 顺序往返测延迟；输出 key=value 行，失败累计并以非 0 退出。
4. 源文件按 1 MiB 块流式生成，避免基准自身整文件分配。
