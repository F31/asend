## Context
现有 `respond_once` 无状态立即回复；P03/K13 要求每接口每秒 8、突发 16，同接口/来源/probe_id 去重 5 秒并随机延迟 0～400ms。

## Goals / Non-Goals
**Goals:** 令牌桶限制、5 秒去重、服务端可复用状态与可控时间测试。
**Non-Goals:** 随机 0～400ms 延迟、多接口独立桶、主动发现 30s 节奏/64KiB 主动探测预算、mDNS、正式基准/双机。

## Decisions
1. `tokens_milli` 以 1/1000 令牌计，补充量 `elapsed_ns * 8 / 1_000_000`，上限 16000。
2. 去重键 `(源 IP, probe_id)`，保留 5 秒内的首次应答；先判重再扣令牌。
3. `last_refill=UNIX_EPOCH` 作为首次初始化哨兵，首调用对齐传入 now。
