## Context
需要可复用于每接口的主动探测字节预算，使用调用方时间便于测试。

## Goals / Non-Goals
**Goals:** 16 KiB 容量、60 秒线性补充、字节精确扣费、时钟回退不补充不报错。
**Non-Goals:** 多接口映射/接口变更重置、探测大小计算/实际发送驱动、应答 0～400ms 延迟、mDNS、正式基准/双机。

## Decisions
1. 以毫字节（bytes*1000）存储，容量 16,384,000；补充 `elapsed_ns * capacity / 60s_ns`，上限容量。
2. `try_spend` 拒绝 bytes=0、bytes*1000 溢出或超过可用额；先 refill 再扣费。
