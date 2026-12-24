# M0.4by mDNS 守护响应循环与停止信号

- 日期：2026-12-22
- 范围：backlog 2.4b2b2b2b2b2a
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；环回 UDP 测试
- 边界：**未接系统 mDNS 库/OS 网卡权限 API/真实 5353 组播/冲突检测/异步运行时集成（2.4b2b2b2b2b2b NOT_RUN）；真实双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/mdns_udp.rs`：`UdpMdnsBackend::serve_loop(stop: Arc<AtomicBool>, poll_timeout)` 循环带读超时收包并调用 `respond_query`，超时/ WouldBlock 继续，stop 为 true 退出返回累计应答数，其他 IO 错误返回 Backend；同步接口供宿主独立线程运行。
- `crates/asend-core/tests/m0_4_mdns_udp.rs`：新增守护线程环回测试：注册 T 广告→线程 serve_loop→客户端查询收到候选→stop 置 true→线程退出 answered≥1（先红灯缺方法）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 147 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 96 passed, 0 failed |

## 未测项与已知限制

- 未实现系统 Bonjour/mDNS 库适配、OS 网卡权限 API、真实 5353 组播加入与多接口监听、冲突检测、随机重复应答延迟、缓存刷新。
- serve_loop 为同步阻塞循环，需调用方放独立线程；未接入 CLI/NodeRuntime 异步事件循环。
- 测试为环回单播，不代表真实局域网组播/无线隔离/多网卡行为。
- 真实双机、断电、Windows/NFC/K06、M0 复核 NOT_RUN。
- 回退：还原 `mdns_udp.rs`、`tests/m0_4_mdns_udp.rs`，删除本变更/证据并还原 `WORK.md` 与 backlog 勾选。
