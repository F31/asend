## Why

UDP mDNS 后端已有组播加入方法但无处绑定 5353 并自动加入 224.0.0.251；需要可授权、可测试的组播绑定入口。

## What Changes

- UdpMdnsBackend 新增 bind_multicast_v4（0.0.0.0:5353 + 224.0.0.251）与 bind_multicast_v4_on（可指定 bind/group/interface 供测试）、local_addr()；拒绝未授权接口；绑定后 join_multicast_v4 并以组播地址+5353 为默认 peer。
- 测试在环回 socket 上 bind_multicast_v4_on 加入组并校验 local_addr；Denied 返回 UnauthorizedInterface。

## Capabilities
### New Capabilities
- `m0-4-mdns-multicast`: mDNS 组播绑定/加入辅助。

## Impact
- 修改 `src/mdns_udp.rs`、`tests/m0_4_mdns_udp.rs`；更新 WORK/OpenSpec。
