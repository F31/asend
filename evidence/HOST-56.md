# HOST-56 远程托管通道并发连接上限与超限快速拒绝

2026-12-28，任务 **HOST-56**（补齐 HOST-42 评审保留风险“无 per-IP/连接级速率限制”的进程级并发连接边界：路径 `serve_hosting_remote_ops` 与 `serve_hosting_remote_member` 统一限制并发连接为 `HOSTING_REMOTE_MAX_CONNECTIONS = 16`，超限连接在 TLS 握手/请求解析前快速关闭；无 wire/ALPN/schema/依赖改动）。工作区含 HOST-19～HOST-55 未提交改动；未提交、未推送。

## 1. 目标与边界

- kernel `config.rs` 新增 `HOSTING_REMOTE_MAX_CONNECTIONS: usize = 16`；
- 两条远程 mTLS serve loop 各自创建 `Arc<Semaphore>`，在 `accept` 后、TLS 握手前 `try_acquire_owned`：获得许可才 `tokio::spawn` 处理连接并持有许可至连接结束/失败自动释放；无许可时立即 `drop(tcp)`，不排队、不分配 TLS/请求资源、不发送应用响应；
- 保留限制：仅为进程/通道级并发上限，不是 per-IP 或请求速率限制，不包含证书轮换/撤销演练、慢 TLS/半开连接压力、真实双机资源耗尽/弱网/独立安全审计（均 `NOT_RUN`）；
- 不修改 r2/X101/`Envelope`/alpn/`hosting.sqlite` schema/依赖；远程控制仍 `DRAFT_NOT_FROZEN`/`NOT_FROZEN`。

## 2. 红灯（test-first）

- 在 `crates/asend-core/tests/hosting_remote_ops.rs` 新增 `remote_ops_bounds_concurrent_connections_and_recovers`，引用 `HOSTING_REMOTE_MAX_CONNECTIONS`；实现前缺常量编译失败退出 **101**（`evidence/HOST-56/red-connection-cap.log`）。

## 3. 最小实现

- `crates/asend-kernel/src/config.rs`：`HOSTING_REMOTE_MAX_CONNECTIONS = 16`；
- `crates/asend-core/src/hosting_remote_ops.rs`：两条 serve 函数新增 `Arc<Semaphore>` 准入与许可持有；超限直接丢弃 TCP；
- 新增 `docs/adr/ADR-017-hosting-remote-bounded-connections.md`、评审记录第 13 节、architecture 守卫（43 项）检查常量/两处 `try_acquire_owned`/许可持有/行为测试/r2 隔离。

## 4. 验证结果

- `hosting_remote_ops` **5 passed**：持有 16 个原始 TCP 连接时第 17 个连接快速关闭（非超时挂起）；释放一个槽位后真实 mTLS `PlatformStatusRead` 成功返回 `HOSTING_REMOTE_OK` 并释放；
- `hosting_remote_member` **5 passed**（`evidence/HOST-56/core-regression.log`）；
- CLI `hosting_remote_ops_cli` **1 passed**、`hosting_member_retrieve_cli` **1 passed**（`cli-regression.log`）；
- architecture **43 passed**（`architecture.log`）；
- `fmt`、`clippy -D warnings`、`openspec validate --all --strict`（127 passed）、`git diff --check` 通过；
- 新网络 `10.0.0.142` 真实双机回归（`evidence/HOST-56/run-real`）：HOST-42 PASS、HOST-43 PASS（SAVED/落盘 SHA-256 `e6ee3d87...f0de`/账本重放不变）、HOST-44 PASS、HOST-43 撤销后重放 `HOSTING_ASSIGNMENT_REVOKED` 且账本不变；无残留隧道/服务；
- 全量 `./scripts/ci-check.sh` 退出 **0**：122 个 cargo test result、**451 passed / 0 failed**，脚本自检通过，openspec **127 passed**（`evidence/HOST-56/ci-check.log`、`ci-check.exit`）。

## 5. 边界与回退

- Windows 客户端包仍为 HOST-55 构建（HOST-56 服务端连接上限在 Linux 服务端生效）；如需 Windows 也作为远程服务端，后续需刷新包。
- 真实双机弱网/断电/kill -9、ENOSPC/EIO、时钟回拨、附件25 容量演练、独立实现/安全审计、平台远程写/接管/租约回收仍 `NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 未勾选。
- 回退：删除 ADR-017、`evidence/HOST-56.md`、`evidence/HOST-56/`、行为测试与 architecture 守卫；还原 config 常量与两条 serve loop 的 Semaphore 准入及 WORK/计划/评审增补；不触碰既有 schema、历史证据或 `evidence/UI-GUIDE-01/`。
