## Context
参考要求 mDNS 委托系统/库且未授权网卡不可发布/浏览。本卡提供无外部依赖的 UDP DNS-SD 编解码/后端，由调用方提供已授权 socket 与目标地址；仍不是系统 Bonjour/mDNS 适配，查询抑制/已知答案/接口权限未实现。

## Goals / Non-Goals
**Goals:** 标准 DNS 名/记录编码（无压缩）、名称指针解码、PTR/SRV/TXT/A/AAAA 解析、T/Q TXT 规则、UDP 发送/接收超时与 goodbye TTL0；环回测试。
**Non-Goals:** 真实 224.0.0.251:5353 组播加入/接口授权探测/系统库同时注册冲突检测、已知答案抑制、缓存刷新全语义、IPv6 scope 解析、真实双机。

## Decisions
1. 编码不压缩、名称/服务名统一小写无尾点比较；记录 class IN/唯一记录带 cache-flush 0x8001。
2. TXT 空写单 0 长度条目；Q 缺/重/错 q 键经 validate_mdns_txt 丢弃；TTL0 撤销响应跳过候选。
3. browse 查询 T/Q 两个 PTR 服务名，socket read timeout 收集响应直到超时；候选地址取同响应 A/AAAA，端口取 SRV，TTL 取各记录最小。
4. 后端 host 覆盖广告 host；register 发送成功后登记 map，失败不登记；unregister 发送 TTL0 后移除，重复卸载 BadRecord("unregistered")。
## 限制
- 未实现系统 mDNS 库委托/组播套接字配置与网卡权限；调用方必须只使用获准 socket 且不得与系统同时注册同实例。
- SRV/PTR 压缩指针跨 rdata 包引用未支持（当前编码无压缩）。
