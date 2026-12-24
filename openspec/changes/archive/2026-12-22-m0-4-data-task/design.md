## Context
DataChannel 读写半部已可并发；调度器可 Clone；业务双工已验证命令/定时泵送/watch 停止模式。

## Goals / Non-Goals
**Goals:** DataDuplex 并发读/写任务、出站命令结果、定时端点泵送/采样、停止；保留原 DataChannel API。
**Non-Goals:** 文件接收直接写入逻辑整合、写超时部分帧恢复、慢消费者 RSS、默认调用方切换。

## Decisions
1. 新增 DataSink trait（+ Send future）使 pump_data 兼容 DataChannel/DataWriteHalf。
2. DataDuplex 复用 BusinessDuplex 的有界通道/oneshot/watch 模式；写任务提交 classified 后端点泵送，sent==0 报 Busy。
3. 调度模式要求 DataChannel 不重复 attach_load，由调度器统一计文件槽额度。
