## Why

mDNS 模型/委托 trait 已存在但无实际 UDP 后端；需要能发送 T/Q 广告、发送查询并解析 PTR/SRV/TXT/A/AAAA 候选的传输实现，作为系统库适配前的可测试后端。

## What Changes

- 新增 mdns_udp 模块：DNS 报文编解码（PTR/SRV/TXT/A/AAAA，查询/响应，名称指针解码，TXT 解析），T/Q 广告编码（PTR+SRV+TXT+地址，TTL 0 用于撤销），查询两个服务名并收集响应候选（Q 缺失/重复 q 键丢弃、TTL 0 goodbye 跳过、TTL 取记录最小值）。
- UdpMdnsBackend 实现 MdnsBackend trait：register 校验/去重/发送广告，unregister 发送 TTL0 goodbye 并移除，browse 发查询/读超时收集候选。
- 新增环回 UDP 测试：Q 服务注册公告→浏览得到候选；缺失 TXT 注册拒绝、T 空 TXT 可注册。

## Capabilities
### New Capabilities
- `m0-4-mdns-udp`: UDP DNS-SD 公告/查询与记录编解码后端。

## Impact
- 新增 `src/mdns_udp.rs`、`tests/m0_4_mdns_udp.rs`、lib 导出；公开 `mdns::validate_candidate` 为 crate 内；更新 WORK/OpenSpec。
