# M0.4bx mDNS 查询响应与已知答案抑制

- 日期：2026-12-22
- 范围：backlog 2.4b2b2b2b2b1
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；环回 UDP 测试
- 边界：**未做系统 mDNS 库/OS 网卡权限 API/真实 5353 组播守护/冲突检测/随机延迟（2.4b2b2b2b2b2 NOT_RUN）；真实双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/mdns_udp.rs`：新增 `decode_mdns_candidates`、`decode_mdns_known_answers`；`UdpMdnsBackend::respond_query`（忽略 QR=1 响应包；按查询问题服务名匹配已注册广告；解析 PTR 已知答案，同服务同实例且 `known_ttl*2 > ad_ttl` 时抑制；对未抑制广告回复完整公告）与 `respond_once(timeout)`（读超时单包处理，超时 Ok(false)）；测试用环回实际收包。
- `crates/asend-core/tests/m0_4_mdns_udp.rs`：新增 responder 测试：T 广告查询回应可解析候选；TTL120 已知答案抑制无响应；TTL10 不抑制并回应（先红灯缺 API）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 146 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 95 passed, 0 failed |

## 未测项与已知限制

- 无系统 mDNS/Bonjour 库适配；无 OS 网卡权限 API；无真实 5353 组播守护循环、接口事件、冲突检测、重复应答随机延迟。
- 已知答案抑制仅按 PTR 同服务/实例与 TTL 比例判断，未完整实现 RFC 6762 全部规则。
- `respond_once` 为单包同步读超时接口，非长期异步守护；未与服务运行时/CLI 接线。
- 真实双机、断电、Windows/NFC/K06、M0 复核 NOT_RUN。
- 回退：还原 `mdns_udp.rs`、`tests/m0_4_mdns_udp.rs`，删除本变更/证据并还原 `WORK.md` 与 backlog 勾选。
