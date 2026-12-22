# A03 首次配对

- 日期：2026-12-22
- 范围：A03（证书身份、TLS 1.3 双向配对入口、Frame 50/51 双向确认、待激活绑定持久化、断线固定指纹重连）
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库）
- 工具链：rustc/cargo 1.96.0；新增依赖见 `docs/adr/ADR-002-a03-pairing-dependencies.md`

## 变更文件

- 新增 `crates/asend-core/src/identity.rs`（自签 Ed25519 证书生成、P02 证书条件校验、SPKI SHA-256、TLS 1.3 mTLS 配置与自定义校验器）
- 新增 `crates/asend-core/src/pairing.rs`（PairCode、PairingSession、PairingWindow、BindingStore、PairingChannel、connect/accept 入口）
- 修改 `crates/asend-core/src/protocol/mod.rs`（Frame 50/51 PairInfo/PairConfirm 解码与编码、Frame 编码辅助）
- 修改 `crates/asend-core/src/lib.rs`、`crates/asend-core/Cargo.toml`、`Cargo.lock`
- 新增 `crates/asend-core/tests/pairing.rs`、`docs/adr/ADR-002-a03-pairing-dependencies.md`
- 更新 `WORK.md`、`openspec/changes/m0-1-proof-loop/tasks.md`

## 依赖与证书互验试验

- 按指南先在 `/tmp/opencode/cert-trial` 独立试验（未进仓库），验证：rcgen 生成 Ed25519 自签证书；x509-parser 解析与自签验签；BasicConstraints CA=false、KeyUsage digitalSignature、EKU clientAuth+serverAuth、CN=asend、SPKI OID 1.3.101.112 参数缺省；本机回环 TLS 1.3 mTLS + ALPN `asend-pair/1` 握手与数据交换成功。
- 正式依赖：tokio、rustls(ring)、tokio-rustls、rcgen、x509-parser(verify)、sha2、getrandom、time、serde/serde_json（提升为运行期用于绑定持久化）；用途/替代/许可证/特性/体积影响/可逆退出见 ADR-002。
- 未关闭证书校验：自定义 `ServerCertVerifier`/`ClientCertVerifier` 强制 P02 条件、自签验签、精确 SPKI pin、本地撤销与 TLSl.3 握手签名校验；仅 TLS 1.3，禁用恢复/早期数据/半 RTT 数据与 TLS 1.2 回调。私钥只存内存，不写日志/证据。

## 失败到通过记录

1. 先写 `crates/asend-core/tests/pairing.rs`，运行 `cargo test -p asend-core --test pairing`，退出 101：`could not find pairing in asend_core`、`encode_pair_confirm_frame` 不存在（真实配对路径不存在）。
2. 首轮实现后测试失败（4 个）：`PairInfo` 帧长度断言写错（实际 58）；`PairConfirm.local_nonce/remote_nonce` 按发送方视角校验写反；测试中取消用例传错对端 pin。按 P02 "local_nonce 为自己、remote_nonce 为对端" 修正后通过。
3. 补证书负向配置测试（错 CN、CA=true、非 digitalSignature KeyUsage、缺 serverAuth、未知关键扩展、有效期>365 天、ECDSA 非 Ed25519），全部按预期拒绝。
4. 最终 `cargo test --workspace --locked` 退出 0：21 个测试通过（A01 1、A02 10、A03 10；其余为 0 tests 脚手架）。

## 覆盖的负向与恢复验证

- 证书：指纹不符 `FingerprintMismatch`、本地撤销 `Revoked`、过期、篡改 DER、截断、错误 profile 全部拒绝。
- 配对状态机：PairCode 严格小写十六进制与段长；Frame 50/51 顺序、重复/重放、nonce 不符、业务帧（PING）拒绝、120 秒到期 `Expired`、取消 `Cancelled`。
- 确认门槛：未完成双方确认不能登记待激活绑定（`NotConfirmed`）；取消不写任何绑定；同绑定重复配对幂等；同主体换钥拒绝；同端点异主体拒绝；已撤销拒绝。
- 窗口：120 秒到期关闭、最多 2 条未确认连接、连续 3 次失败关闭、成功重置连续失败计数。
- 真实回环 TLS：两端用 `asend-pair/1` 完成双向确认；断开后以固定 SPKI pin 和 `asend/1` 重连成功；错误 pin 重连握手失败；待激活绑定落盘重载后仍为 Pending，`activate_after_agree(..., false)` 拒绝激活，`true` 才激活；配对 ALPN 上收到业务帧在真实 TLS 连接中被拒绝。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 21 通过（contract_vectors 1、wire_codec 10、pairing 10） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `git diff --check` | 不适用 | 非 Git 目录 |

## 已知限制与未测项

- 配对窗口配额（2 条未确认/3 次失败）由 `PairingWindow` 实现并测试；`accept_pairing` 当前不强制注入窗口，调用方需在 A04 的服务入口中先 `try_admit`/`release`。
- 活动激活动作目前由 `BindingStore::activate_after_agree(..., agree_succeeded)` 表达；真实 HELLO/AGREE 协商与协商结果判定在 A04 实现。
- TLS 证书当前使用真实系统时间校验，未做大时钟偏移/闰秒专项；未做跨平台（Windows）验证。
- 未测：真实双机、断网/时钟异常、私钥持久化与密钥库、A04 业务会话、A05 收件、A06 故障恢复。
- 回退：移除 `identity.rs`/`pairing.rs` 与 `tests/pairing.rs`、回退 `protocol/mod.rs` 编码与 Pair 消息、从 `Cargo.toml` 移除 ADR-002 依赖并恢复 `Cargo.lock`，还原 `lib.rs` 与 `WORK.md`/tasks 勾选。

## 下一步

- A04 正式业务会话：指定地址重连、HELLO/AGREE 能力协商、C/M 共享 T 连接、缺能力/错误入口/同名异端点/握手中止拒绝、未启用提供方不监听；并在 AGREE 成功后调用 A03 的激活门槛。
