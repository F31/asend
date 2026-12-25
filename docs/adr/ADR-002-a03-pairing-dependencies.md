# ADR-002 A03 配对传输与证书依赖准入

- 日期：2026-12-22
- 状态：已采纳（A03 首次配对；后续 A04/A05 继续使用同一组基础依赖；ARC-11/12 将纯数据/动作移入 `asend-kernel`，TLS 证书/网络仍留在 `asend-core` 的 `identity.rs`/`pairing.rs`，并可随 feature 裁剪）
- 范围：M0.1 / A03 证书、TLS 1.3 双向认证、配对连接与绑定持久化

## 问题

A03 需要按 D02 P02 与 `contracts/pairing.md` 实现 TLS 1.3 双向 Ed25519 自签证书、配对专用 ALPN `asend-pair/1`、Frame 50/51 双向确认、待激活绑定持久化与断线重连，且不得关闭证书校验。A01 仅引入测试用 JSON 解析；A02 未引入运行期依赖。需要选定网络异步运行时、TLS、证书生成/解析与随机数依赖。

## 候选与准入

| 依赖 | 用途 | 替代 | 许可证 | 默认特性/启用特性 | 平台与体积影响 |
|---|---|---|---|---|---|
| `tokio` | 异步 TCP、计时、测试运行时 | std 线程+阻塞 socket | MIT | 启用 `rt-multi-thread`、`macros`、`net`、`io-util`、`time`、`sync`，关闭默认特性 | 仅 Linux/WSL 本机验证；增加编译时间与二进制体积，M0 必需（D03 K05） |
| `rustls` | TLS 1.3 双向认证与自定义证书校验 | 系统 OpenSSL | Apache-2.0 OR MIT OR ISC | 关闭默认特性，启用 `ring`、`std`；禁用 TLS1.2 | 纯 Rust + ring；避免系统 OpenSSL 版本差异 |
| `tokio-rustls` | 异步 TLS 适配 | 手写非阻塞 TLS | MIT OR Apache-2.0 | 关闭默认特性，启用 `ring` | 仅薄封装 |
| `ring`（经 rustls） | TLS 握手/Ed25519 签名验证（不直接依赖，由 rustls 提供） | aws-lc-rs | ISC 等 | 由 rustls 管理 | 含少量 C/汇编，已验证可构建 |
| `rcgen` | 生成自签 X.509 v3 Ed25519 证书 | 手写 DER | MIT OR Apache-2.0 | 关闭默认特性，启用 `crypto`、`ring` | 仅证书签发与本机身份初始化使用 |
| `x509-parser` | 严格解析与自签/用途/时间/扩展校验 | rustls-webpki 内部 API | MIT OR Apache-2.0 | 启用 `verify` | 解析证书 DER；不用于信任判断替身 |
| `sha2` | SPKI SHA-256 与 pair code 指纹 | ring digest 直调 | MIT OR Apache-2.0 | 默认 | 纯 Rust，小体积 |
| `getrandom` | nonce/序列号随机数（系统熵） | rand | MIT OR Apache-2.0 | 默认 | 轻量系统调用 |
| `time` | 证书有效期与当前时间（rcgen 已依赖） | 手算系统时间 | MIT OR Apache-2.0 | 默认 | 无新增树（rcgen 已引入） |
| `serde`/`serde_json` | 待激活/活动绑定持久化（A03 起运行期） | 手写行格式 | MIT OR Apache-2.0 | 由 A01 dev-dependency 提升为运行期，`serde` 仅 `derive` | 小幅增加体积，避免手写易错格式 |

## 验证结果（/tmp/opencode/cert-trial）

在独立临时工程中完成最小试验（未写入仓库）：

1. `rcgen` 生成 Ed25519 自签证书，`IsCa::ExplicitNoCa` 产出 `BasicConstraints` 关键扩展 CA=false，`KeyUsage` 关键扩展仅 digitalSignature，EKU 同时 clientAuth/serverAuth，CN=asend，issuer=subject，序列号非零正数，有效期 30 天。
2. `x509-parser` 解析并 `verify_signature(None)` 自签校验通过；SPKI 算法 `1.3.101.112` 且参数缺省；SHA-256 指纹稳定。
3. 本机 `127.0.0.1` 回环 TLS 1.3 双向认证握手成功：自定义 `ServerCertVerifier`/`ClientCertVerifier` 校验证书条件与精确 SPKI pin，ALPN 双方均为 `asend-pair/1`，交换 4 字节数据成功；禁用 TLS1.2 回调未触发。
4. 试验发现 `x509_parser::prelude::*` 会遮蔽外部 `time` crate，正式代码避免 glob 导入并显式使用 `::time::` 或 `rcgen::date_time_ymd`。

## 决定

1. 采用 Tokio + rustls(ring) + tokio-rustls 构建 A03 配对与后续业务传输；仅允许 TLS 1.3，禁用 0-RTT/恢复/明文回退，不关闭证书校验。
2. 自定义证书校验器在握手时执行 P02 凭据规则：X.509 v3、CN=asend、自签自检验签、序列号非零正、BasicConstraints 存在且 CA=false、KeyUsage 仅 digitalSignature、EKU 含 clientAuth/serverAuth、有效期 ≤365 天且覆盖当前时间、SPKI Ed25519 参数缺省、未知关键扩展拒绝、本地撤销表拒绝、精确 SPKI pin 匹配；握手签名验证使用 `rustls::crypto::verify_tls13_signature` 与 ring 算法集。
3. 证书/私钥只在身份加载期内存持有；私钥不写日志、不进证据。证书生成仅用于本地初始化/测试，测试凭据不进入正式发布配置。
4. 绑定持久化使用 `serde_json` 文件，保存状态（Pending/Active）、主体、端点 SPKI pin 与到期时间；加载时 Pending 仍为 Pending，不得自动激活。
5. A05 存储仍按 `storage.yaml` 选 SQLite 并另立 ADR；本 ADR 不提前引入 SQLite。

## 可逆退出

移除 `identity`/`pairing` 模块与对应测试、从 `Cargo.toml` 去掉上述依赖并还原 `serde/serde_json` 为 dev-dependencies、更新锁文件即可回到 A02 状态。`reference/` 与 `docs/asend_V0.10.1` 不受影响。
