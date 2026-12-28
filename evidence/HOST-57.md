# HOST-57 远程同操作并发幂等串行化

2026-12-28，任务 **HOST-57**（补齐 HOST-53/54 之后评审保留风险“并发同 operation 竞争未做压力演练”：同一 `AppService`/进程内远程 ops 与会员取件请求在操作级临界区串行化，避免并发同 `operation_id` 会员取件重复扣减带宽或误报 `HOSTING_VERSION_CONFLICT`；无 wire/ALPN/schema/依赖改动）。工作区含 HOST-19～HOST-56 未提交改动；未提交、未推送。

## 1. 目标与边界

- `AppService` 新增共享 `Arc<Mutex<()>>` `hosting_remote_lock` 与 `lock_hosting_remote_operation()`；`AppService` clone 共享同一锁；
- `process_hosting_remote_ops_request` 与 `process_hosting_remote_member_request` 在完成身份/纯逻辑校验后获取该锁，覆盖“读取既有 replay → 执行/计费 → 原子保存 replay+审计”，返回自动释放；
- 保留语义：首个会员取件成功写 `MEMBER_RETRIEVE_DELIVERED` 并扣减一次带宽；同操作同摘要并发/后续请求走 replay（仍校验撤销/降级/过期/摘要，跳过重复计费）并写 `MEMBER_RETRIEVE_REPLAYED`；异摘要 `OPERATION_CONFLICT`、时钟回拨 `CLOCK_UNTRUSTED`、撤销拒绝不变；
- 保留限制：仅单进程内串行化，不是分布式锁/多进程协调；带宽扣减、内容读取与 replay/审计仍不在同一 SQLite 事务；真实多进程并发、断电/kill -9、崩溃窗口、ENOSPC/EIO、真实双机并发压力、独立安全审计仍 `NOT_RUN`；
- 不修改 r2/X101/`Envelope`/ALPN/`hosting.sqlite` schema/依赖；远程控制仍 `DRAFT_NOT_FROZEN`/`NOT_FROZEN`。

## 2. 红灯（test-first）

- 新增 `member_retrieval_concurrent_same_operation_is_idempotent_and_charged_once`：8 个线程经 barrier 同时调用 `process_hosting_remote_member_request`（同 `operation_id`/摘要/nonce，源文件已删除）。
- 实现前失败退出 **101**：首个并发失败请求返回 `HOSTING_VERSION_CONFLICT`（`evidence/HOST-57/red-concurrent-operation.log`）。

## 3. 最小实现

- `crates/asend-core/src/app/mod.rs`：`hosting_remote_lock: Arc<Mutex<()>>`（两种 feature composition 均初始化）、`lock_hosting_remote_operation()`（锁中毒时恢复内部 guard）；
- `crates/asend-core/src/hosting_remote_ops.rs`：两条处理函数获取操作锁；
- 新增 `docs/adr/ADR-018-hosting-remote-concurrent-operation-serialization.md`、评审记录第 14 节、architecture 守卫（44 项）检查共享字段/两处初始化/两处持锁/测试/r2 隔离。

## 4. 验证结果

- 修复后并发测试通过：8 个请求全部成功且返回相同对象字节；带宽账本 `used_bytes` 仅一份对象大小、`revision=1`；`MEMBER_RETRIEVE_DELIVERED` 恰 1 条、`MEMBER_RETRIEVE_REPLAYED` 恰 7 条（`evidence/HOST-57/green-concurrent-operation.log`）；
- `hosting_remote_member` **6 passed**、`hosting_remote_ops` **5 passed**（`core-regression.log`）；
- CLI `hosting_remote_ops_cli` **1 passed**、`hosting_member_retrieve_cli` **1 passed**（`cli-regression.log`）；
- architecture **44 passed**（`architecture.log`）；
- `fmt`、`clippy -D warnings`、`openspec validate --all --strict`（127 passed）、`git diff --check` 通过；
- 新网络 `10.0.0.142` 真实双机回归（`evidence/HOST-57/run-real`）：HOST-42 PASS、HOST-43 PASS（SAVED/落盘 SHA-256 `e6ee3d87...f0de`/账本重放不变）、HOST-44 PASS、HOST-43 撤销后重放 `HOSTING_ASSIGNMENT_REVOKED` 且账本不变；无残留隧道/服务；
- 全量 `./scripts/ci-check.sh` 退出 **0**：122 个 cargo test result、**454 passed / 0 failed**，脚本自检通过，openspec **127 passed**（`evidence/HOST-57/ci-check.log`、`ci-check.exit`）。

## 5. 边界与回退

- Windows 客户端包仍为 HOST-55 构建；HOST-57 锁改动在 Linux 服务端生效，客户端协议/CLI 行为不变；如需 Windows 作为远程服务端需后续刷新包。
- 真实多进程并发同操作、断电/kill -9、ENOSPC/EIO、弱网/容量、独立实现/安全审计、平台远程写/接管/租约回收仍 `NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 未勾选。
- 回退：删除 ADR-018、`evidence/HOST-57.md`、`evidence/HOST-57/`、并发测试与 architecture 守卫；移除 `hosting_remote_lock`/`lock_hosting_remote_operation` 及两处持锁；还原 WORK/计划/评审增补；不触碰既有 schema、历史证据或 `evidence/UI-GUIDE-01/`。
