## Context
随机延迟需可测试且不引入新依赖；已有 getrandom 与 tokio sleep。

## Goals / Non-Goals
**Goals:** 延迟映射 0～400ms；respond_once 发送前等待；延迟不超过上限。
**Non-Goals:** 随机性统计质量验证、旧自由函数 respond_once 改造、按负载自适应延迟、mDNS、正式基准/双机。

## Decisions
1. `response_delay(seed) = seed % 401 ms`；边界 0/400/401 可预测。
2. respond_once 每次读取 2 字节 getrandom 作为种子，读取失败返回 Io，随后 sleep 再编码发送；拒绝/去重请求不延迟。
