# M0.4bz mDNS 5353 组播绑定/加入辅助

- 日期：2026-12-22
- 范围：backlog 2.4b2b2b2b2b2b1
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；环回组播加入测试
- 边界：**未接系统 mDNS 库/OS 网卡权限 API/真实 5353 端口配置/多接口 IPv6 完整绑定/冲突检测（2.4b2b2b2b2b2b2 NOT_RUN）；真实双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/mdns_udp.rs`：新增 `bind_multicast_v4`（绑定 0.0.0.0:5353，组 224.0.0.251）、`bind_multicast_v4_on`（可注入 bind/group/接口供测试）、`local_addr()`；未授权接口返回 UnauthorizedInterface；绑定后 join_multicast_v4 并以 group:5353 作为默认 peer；local_ip 非 unspecified 用绑定 IP，否则接口地址。
- `crates/asend-core/tests/m0_4_mdns_udp.rs`：新增测试：环回 127.0.0.1:0 绑定并加入 224.0.0.251/127.0.0.1，断言 local_addr 非零端口；Denied 构造返回 UnauthorizedInterface（先红灯缺方法）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 148 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 97 passed, 0 failed |

## 未测项与已知限制

- 未绑定/监听真实 5353 端口，未验证多实例复用地址/与系统 mDNS 共存；未做多接口同时加入或 IPv6 组播绑定。
- 未接系统 Bonjour/mDNS 库或 OS 网卡权限 API；权限仍由调用方传入 InterfacePermission。
- 未实现冲突检测、随机响应延迟、完整缓存刷新/查询抑制语义；真实无线隔离/组播转发未测。
- 真实双机、断电、Windows/NFC/K06、M0 复核 NOT_RUN。
- 回退：还原 `mdns_udp.rs`、`tests/m0_4_mdns_udp.rs`，删除本变更/证据并还原 `WORK.md` 与 backlog 勾选。
