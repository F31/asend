# M0.4ca mDNS 实例冲突检测

- 日期：2026-12-22
- 范围：backlog 2.4b2b2b2b2b2b2a
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；环回 UDP 测试
- 边界：**未接系统 mDNS/Bonjour 库、OS 网卡权限 API、真实 5353 配置、完整 RFC 6762 probing/重命名（2.4b2b2b2b2b2b2b NOT_RUN）；真实双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/mdns.rs`：`MdnsError` 增 `Conflict` 与显示文本。
- `crates/asend-core/src/mdns_udp.rs`：新增 `conflict_check(ad, timeout)`：发送该服务 PTR 查询并读取候选，若同 `instance_label` 且端口或地址不同则返回 true；`register_with_conflict_check`：先广告校验/接口校验/已注册重复检查，再冲突检测（冲突返回 Conflict 且不注册），否则调用 register。
- `crates/asend-core/tests/m0_4_mdns_udp.rs`：新增测试：已有同标签端口7300实例时，同标签端口7301注册返回 Conflict；不同标签可成功注册（先红灯缺方法/错误变体）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 149 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 98 passed, 0 failed |

## 未测项与已知限制

- 未实现 RFC 6762 完整 probing（三次探测间隔、重命名/退避）；冲突检测基于一次查询和单次超时读响应。
- 未接系统 Bonjour/mDNS 库或 OS 网卡权限 API；真实 5353 组播、多接口、IPv6、与系统同实例共存未测。
- 冲突判断仅比较实例标签与端口/地址，未比较多主机名/全部记录集；测试用环回排队公告模拟响应。
- 真实双机、断电、Windows/NFC/K06、M0 复核 NOT_RUN。
- 回退：还原 `mdns.rs`、`mdns_udp.rs`、`tests/m0_4_mdns_udp.rs`，删除本变更/证据并还原 `WORK.md` 与 backlog 勾选。
