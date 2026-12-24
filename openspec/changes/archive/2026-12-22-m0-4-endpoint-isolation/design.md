## Context
ScheduledWork 已有 endpoint 字段，但排水接口无端点过滤。文件 scheduled 传输持有一个连接和一个 endpoint，应只处理该端点工作。

## Goals / Non-Goals
**Goals:** 按端点过滤控制/应用/数据队列，保持既有全局 DRR/端点轮转行为；驱动端点范围泵送；TransferIo 使用端点范围泵送。
**Non-Goals:** 多端点并发工作线程、每端点独立队列重构、group 调度接口、双工循环。

## Decisions
1. 取批内部函数增加 `Option<[u8;16]>` 过滤；全局接口传 None 保持现有行为。
2. 过滤时按队列顺序查找匹配端点项，并保持 P0 burst、DRR 赤字、字节释放逻辑；无匹配则停止，不误取其他端点。
3. 驱动端点范围函数调用对应 drain；TransferIo 的提交/泵送均限定当前连接 endpoint。
