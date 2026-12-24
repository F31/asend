## Why

UDP DNS-SD 后端已能发布/浏览/编码已知答案，但收到查询时不会按已注册广告回应，也未执行已知答案抑制；D02 P03.2 要求查询抑制委托实现且重复应答受抑制。

## What Changes

- mdns_udp 增 decode_mdns_candidates / decode_mdns_known_answers；UdpMdnsBackend 增 respond_query（仅 QR=0 查询，按问题服务匹配已注册广告，已知答案 TTL*2 > 广告 TTL 时抑制）与 respond_once（带读超时收一包并响应）。
- 测试：T 广告收到查询后回应候选；相同实例已知答案 TTL120 抑制（无响应）；低 TTL10 不抑制并回应；未授权接口测试保持。

## Capabilities
### New Capabilities
- `m0-4-mdns-responder`: mDNS 查询响应与已知答案抑制。

## Impact
- 修改 `src/mdns_udp.rs`、`tests/m0_4_mdns_udp.rs`；更新 WORK/OpenSpec。
