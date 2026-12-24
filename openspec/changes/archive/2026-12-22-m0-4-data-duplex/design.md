## Context
D 通道帧格式为 4 字节大端长度 + 帧体，最大 4 MiB+1024。读超时需避免破坏已接收字节。

## Goals / Non-Goals
**Goals:** 读写半部可拆分并发使用；读超时可配置且超时不清空已收缓冲；原 DataChannel 方法兼容。
**Non-Goals:** 写超时中断后的帧恢复、DataDuplex 高层任务封装、接收额度/背压改造、正式基准。

## Decisions
1. `DataChannel` 持有 ReadHalf/WriteHalf；`into_split` 返回独立半部，可分别移入任务。
2. `DataReadHalf` 自维护帧缓冲，循环先尝试从缓冲解析完整帧，否则以 `read` 读取块并追加；超时仅返回错误，缓冲保留，后续调用可继续。
3. 超时字段默认 30 秒；提供 `set_read_timeout`/`set_write_timeout`。写路径沿用原写超时行为，未声称中断后可恢复。
