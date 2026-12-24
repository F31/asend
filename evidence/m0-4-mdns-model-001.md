# M0.4br mDNS/DNS-SD 记录模型与系统库委托边界

- 日期：2026-12-22
- 范围：backlog 2.4b2b2b2a，mDNS 记录校验、缓存上限与委托接口
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未实现实际 mDNS 套接字/组播、DNS 报文编解码或系统库适配（2.4b2b2b2b，未引入依赖）；未做未授权网卡权限探测；真实双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/mdns.rs`：新增 T/Q 服务名常量（`_asend._tcp.local.`/`_asend._udp.local.`）、`q=q1`、90s 缓存上限；`InstanceLabel`（随机非零 16 字节、严格 32 小写 hex 编解码、拒绝零标签）；`validate_mdns_txt`（T 必须空；Q 必须唯一 q=q1，缺失/重复/错值拒绝）；`MdnsCandidate`、`MdnsCache`（TTL 取 min(ttl,90s)、按 interface/address/scope_id/port/kind 去重、到期清理、remove_interface）；`MdnsAdvertisement::validate`；`MdnsBackend` trait 与 `MdnsRegistrar`（校验广告、阻止同 interface/kind/label 重复注册、禁用后可重注册、browse 结果逐项校验）。
- `crates/asend-core/src/lib.rs`：导出 `pub mod mdns`。
- `crates/asend-core/tests/m0_4_mdns_model.rs`：4 个测试覆盖标签/TXT/缓存/广告/重复注册与卸载后重注册（先红灯缺模块）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 136 通过（新增 4 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 89 passed, 0 failed |

## 未测项与已知限制

- `MdnsBackend` 只有 trait/内存测试后端；没有真实 mDNS 系统库或套接字实现，查询抑制/撤销由未来系统库适配负责。
- 未实现 DNS PTR/SRV/TXT/A/AAAA 报文编解码与组播。
- 未做未授权网卡权限探测/接口消失平台事件/真实移动端 Bonjour 声明。
- 缓存仅按记录 TTL 与 90s 上限处理，未接入真实响应/记录来源重排。
- 真实双机、断电、Windows/NFC/K06、M0 复核 NOT_RUN。
- 回退：删除 `mdns.rs`、`tests/m0_4_mdns_model.rs`、本变更与证据，并还原 `lib.rs`、`WORK.md` 与 backlog 勾选。
