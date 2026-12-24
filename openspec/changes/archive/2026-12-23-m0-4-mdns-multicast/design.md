## Context
系统 mDNS 守护需绑定 5353/加入组播组；测试不能占用 5353，因此提供 on 版本可注入 bind/group/interface。

## Goals / Non-Goals
**Goals:** 授权检查；绑定 socket；确定 local_ip（非 unspecified 用绑定 IP，否则接口地址）；加入 IPv4 组播；默认 peer 为 group:5353；测试环回加入。
**Non-Goals:** 系统 Bonjour 库/OS 网卡权限 API/多接口同时加入/IPv6 完整绑定/冲突检测/真实无线组播/双机。

## Decisions
1. bind_multicast_v4 调用 bind_multicast_v4_on(0.0.0.0:5353, 224.0.0.251, ...)。
2. bind_multicast_v4_on 先检查 permission，再 bind、构造 new_authorized、join_multicast_v4；任一步失败返回对应错误。
3. 测试使用 127.0.0.1:0 与组 224.0.0.251/接口 127.0.0.1，只断言绑定成功、local_addr 非零端口与 Denied 拒绝，不绑定真实 5353。
