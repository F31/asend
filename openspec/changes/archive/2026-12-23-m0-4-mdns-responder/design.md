## Context
当前后端只主动发送公告、查询并读响应；无守护响应循环。参考要求 mDNS 查询抑制委托系统/库；本卡提供基础响应与已知答案抑制执行。

## Goals / Non-Goals
**Goals:** 查询解析/匹配已注册广告/TTL 抑制；respond_once 收一包；环回测试真实 UDP 查询回应。
**Non-Goals:** 系统 Bonjour 库适配、OS 网卡权限 API、真实 5353 组播守护、完整重复应答随机延迟/缓存刷新/冲突检测。

## Decisions
1. respond_query 忽略 QR 响应包；问题服务名（规范化小写无尾点）与广告 kind 服务名匹配；对每个未抑制广告发送完整公告响应。
2. 已知答案来自查询 PTR 记录（decode_mdns_known_answers）；同服务同实例且 known_ttl*2 > 广告 TTL 秒时抑制。
3. respond_once 设置读超时，收一包调用 respond_query；超时返回 Ok(false)，其他 IO 错误 Backend。
