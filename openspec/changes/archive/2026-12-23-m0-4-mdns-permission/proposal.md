## Why

D02 P03.2 要求未授权网卡不可发布/浏览，mDNS 使用 5353 组播，查询抑制可带已知答案；此前 UDP 后端无条件信任接口且无组播/已知答案入口。

## What Changes

- mdns_udp 增 MDNS_PORT=5353、MDNS_MULTICAST_V4=224.0.0.251、InterfacePermission{Granted,Denied}；new_authorized 在 Denied 返回 MnssError::UnauthorizedInterface；join_multicast_v4/v6 方法。
- 新增 encode_mdns_query_with_known_answers(services, known_answers) 编码 PTR 已知答案（ANCOUNT/TTL/实例名），encode_mdns_query 复用。
- 测试拒绝未授权接口并校验已知答案查询头计数与问题名解析。

## Capabilities
### New Capabilities
- `m0-4-mdns-permission`: mDNS 网卡授权边界与组播/已知答案查询编码。

## Impact
- 修改 `src/mdns.rs`、`src/mdns_udp.rs`、`tests/m0_4_mdns_udp.rs`；更新 WORK/OpenSpec。
