# M0.4bo 发现实际 UDP 循环驱动与停止信号

- 日期：2026-12-22
- 范围：backlog 2.4b2b2b1，发现服务 UDP 循环、预算/节奏/缓存与生命周期停止
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未实现 mDNS/DNS-SD（2.4b2b2b2，按 D02 P03 委托系统/库，未引入依赖）；OS 平台信号未与发现服务直接耦合；多网卡接口枚举/广播自动发现、真实平台权限/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/discovery.rs`：新增 `DiscoveryCadence::next_due` 与 `DiscoveryService`（Arc<UdpSocket> + DiscoveryResponder + DiscoveryCadence + DiscoveryProbeBudget + DiscoveryCache）；`run(stop watch)` 事件循环 select 收包/节奏睡眠/停止；坏包忽略；Probe 复用应答预算/5s 去重与随机 0～400ms 延迟；周期到点 `probe_round` 随机探针按 16KiB/分钟预算发送到目标并记录待决 probe_id，匹配的 Response 写入缓存；`handle_datagram`/`remember_probe`/`candidates` 可测试。
- `crates/asend-core/tests/m0_4_discovery_loop.rs`：新增坏包忽略+合法 Probe 应答+停止信号、主动探测发包、主动响应缓存 3 个测试（先红灯缺 DiscoveryService）。
- `crates/asend-core/tests/m0_3_transfer_control.rs`：为 `same_resume_id_replays_ranges_and_accept_while_waiting_d` 在 D 断开后加 50ms 让接收端处理已发块，消除与 Resume 竞态导致的偶发 ranges=0 失败。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 132 通过（新增 3 测试；复跑通过） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 78 passed, 0 failed |

## 未测项与已知限制

- mDNS/DNS-SD（_asend._tcp.local / _asend._udp.local，q=q1）未实现；按参考需委托系统/库处理查询抑制/撤销，本卡未引入新依赖。
- DiscoveryService 的停止由 watch 信号驱动；OS SIGINT/SIGTERM 由既有 `signals` 模块处理，尚未直接桥接到本服务。
- 主动探测目标地址由调用方传入；未做多网卡接口枚举、广播/组播地址自动选择与接口权限检查。
- 单预算实例按单一 socket 计；接口级 16KiB/分钟预算需每接口独立 socket/service。
- 正式基准、双机、断电、Windows/NFC/K06、M0 复核 NOT_RUN。
- 回退：还原 `discovery.rs`、新测试与 m0_3 测试 50ms 等待，删除本变更/证据并还原 `WORK.md` 与 backlog 勾选。
