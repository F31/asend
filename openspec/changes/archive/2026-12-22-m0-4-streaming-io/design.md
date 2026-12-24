## Context
块大小由清单约束（≤4 MiB），文件读取应只保留单块缓冲；摘要读取固定 64 KiB。D 通道待发帧与调度器 pending 仍各持有有限块缓冲。

## Goals / Non-Goals
**Goals:** 消除整文件 `fs::read`；保持摘要、块校验、错误语义；固定内存上界与块大小相关。
**Non-Goals:** 源文件改动检测（发送期间被修改）、零拷贝/sendfile、接收端随机写优化、真实 RSS 测量。

## Decisions
1. `blake3_file` 使用 64 KiB 栈缓冲循环 read，返回 `(size, digest)`。
2. 发送块按 offset 循环 read_exact 到 `block_bytes` 大小的 Vec，发送后释放；resume 从 start 对齐读取。
3. 接收摘要对零字节缺失文件保留原行为（空摘要），其余 IO/大小错误映射为 MissingBlock。
