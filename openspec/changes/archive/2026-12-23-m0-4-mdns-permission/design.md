## Context
系统 mDNS 库/平台权限 API 未接入；本卡提供平台权限判定入口与组播加入/已知答案编码，不实现真实 OS 权限探测与守护循环。

## Goals / Non-Goals
**Goals:** Denied 接口构造即拒绝；5353/224.0.0.251 常量；join_multicast_v4/v6 委托 socket；已知答案 PTR 查询编码。
**Non-Goals:** OS 网卡授权 API 查询/系统 Bonjour 库适配；守护响应循环中的已知答案抑制执行；真实 5353 组播测试/接口权限实机。

## Decisions
1. new() 保持既有信任调用方行为（Granted），新增 new_authorized 显式权限；Denied 返回 UnauthorizedInterface 且不创建后端。
2. 组播加入直接调用 std UdpSocket join_multicast_v4/v6，失败映射 Backend；不自动选择接口。
3. 已知答案仅编码到查询应答区（PTR/IN/TTL），不在此函数执行 >半TTL 过滤，调用方负责预登记；现有查询复用空已知答案路径。
