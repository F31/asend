# device-pairing Specification

## Purpose
TBD - created by archiving change m0-1-proof-loop. Update Purpose after archive.
## Requirements
### Requirement: 配对专用入口与证书身份
首配 MUST 仅在用户主动打开的 120 秒窗口内、通过 ALPN `asend-pair/1` 的 TLS 1.3 双向证书连接进行；证书 MUST 为单张自签 X.509 v3 Ed25519（RFC 8410），启用 clientAuth 与 serverAuth，有效期不超过 365 天；MUST 核对实际对端证书 DER SPKI 的 SHA-256 与握手证明、时间、用途、自签与本地撤销；MUST NOT 关闭证书校验或用名字/地址代替精确绑定。

#### Scenario: 指纹不符或证书过期
- **WHEN** 对端证书指纹与声明不符、已过期、换钥、已撤销或握手证明失败
- **THEN** 配对立即失败并关闭连接，不登记绑定、不发送业务帧

### Requirement: Frame 50/51 双向确认
双方 MUST 先各发送一条 Frame 50 `PairInfo`（16 字节非零 ID、每次新生成的 16 字节 nonce），按 `asend-pair:1:<domain>:<peer>:<spki>:<nonce>` 严格格式展示；各自本地确认后 MUST 发送 Frame 51，其中 `local_nonce` 为己方、`remote_nonce` 为对方、`decision=1` 确认或 `2` 取消；只允许先各一条 50 再各一条 51。

#### Scenario: 错序、重放或取消
- **WHEN** 出现错序、重复/重放、字段缺失、显式非法值、任一拒绝或超时
- **THEN** 立即关闭连接、清理暂存会话，不产生待激活或已激活绑定

#### Scenario: 配对通道收到业务帧
- **WHEN** `asend-pair/1` 上出现业务帧或尝试下发业务
- **THEN** 拒绝并关闭配对连接，配对通道不承载业务

### Requirement: 待激活绑定与重连激活
双向确认后 MUST 只登记待激活绑定；断开后 MUST 用固定指纹重建双向业务连接，并在原窗口到期时清理未激活绑定；待激活绑定 MAY 用于 HELLO 身份检查，只有 `AGREE` 成功才激活；已激活同一绑定重复配对幂等；换钥、主体冲突或已撤销 MUST NOT 覆盖旧绑定。

#### Scenario: 重启时错误激活
- **WHEN** 接收端在待激活状态重启并尝试直接进入业务，或携带错误指纹/撤销状态重连
- **THEN** 绑定不激活，业务拒绝，需重新授权或重新配对

