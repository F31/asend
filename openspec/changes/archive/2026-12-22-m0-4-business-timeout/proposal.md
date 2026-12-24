## Why

业务连接建立后仍使用握手 read_exact + 固定 10 秒超时；超时调用非帧级可恢复且无法配置，影响长连接与后续文件控制超时/取消竞态。需要与 DataChannel 一致的帧缓冲读取、可配置超时与超时后继续接收。

## What Changes

- BusinessReadHalf 持有帧缓冲与可配置读超时；新增长度前缀分块读取循环，超时保留已读字节，后续 receive 可继续。
- BusinessConnection 持有 BusinessReadHalf/BusinessWriteHalf，原 API 保持兼容；新增 set_read_timeout；默认读超时调整为 30 秒，握手步骤仍为 10 秒。
- Ping 自动 Pong 继续经共享写锁发送；业务写入/生命周期/额度语义不变。
- 新增测试：短读超时空闲报错后连接可继续收发 Ping/Pong。

## Capabilities
### New Capabilities
- `m0-4-business-timeout`: 业务连接帧缓冲读与可配置超时。

## Impact
- 修改 `business.rs`；新增 `tests/m0_4_business_timeout.rs`；更新 WORK/OpenSpec。
