## Why

D02 P03.2 要求 mDNS 仅作独立 DNS-SD 试验：T 服务 _asend._tcp.local.、Q 服务 _asend._udp.local. 且 TXT 必含 q=q1；TXT 缺失/重复 q 键丢弃；实例标签 16 随机字节=32 位小写十六进制；缓存 TTL 取记录 TTL 与 90 秒最小；按接口/地址族/scope/端口/承载去重；委托系统/库注册与撤销且禁止重复注册。此前只有原生 UDP 发现，无上述模型/委托边界。

## What Changes

- 新增 mdns 模块：InstanceLabel（随机/解析/32 小写 hex）、MdnsServiceKind T/Q、validate_mdns_txt、MdnsCandidate、MdnsCache（TTL≤90s、去重、接口移除）、MdnsAdvertisement::validate、MdnsBackend trait 与 MdnsRegistrar（阻止同接口/类型/标签重复注册，校验浏览结果）。
- 新增 4 个纯模型测试覆盖标签、TXT 规则、缓存 TTL/去重/接口移除、广告校验与重复注册保护。

## Capabilities
### New Capabilities
- `m0-4-mdns-model`: mDNS/DNS-SD 记录模型、缓存与系统库委托边界。

## Impact
- 新增 `src/mdns.rs`、`tests/m0_4_mdns_model.rs`、lib 导出；更新 WORK/OpenSpec。
