## Why

mDNS 注册目前直接发公告；若网络上已存在同实例标签但端口/地址不同的实例，应检测冲突并拒绝注册。

## What Changes

- MdnsError 增 Conflict；UdpMdnsBackend 增 conflict_check（发服务查询并读取响应候选，匹配同实例标签但端口或地址不同则冲突）与 register_with_conflict_check（校验接口/重复注册后先检测再注册）。
- 测试：已有同标签端口7300实例时，7301 的新实例注册返回 Conflict；不同标签可成功注册。

## Capabilities
### New Capabilities
- `m0-4-mdns-conflict`: mDNS 同实例标签冲突检测。

## Impact
- 修改 `mdns.rs`、`mdns_udp.rs`、`tests/m0_4_mdns_udp.rs`；更新 WORK/OpenSpec。
