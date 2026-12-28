# HOST-58 平台远程事件读取预读与提交后无读窗口

2026-12-28，任务 **HOST-58**（补齐 HOST-54 评审保留风险“events 读取在事务提交后失败时 replay 已存在但无新 payload 的窗口”：`PlatformEventsRead` 保存前先完成事件预读，存储合同返回已持久审计事件 ID，应用层在内存构造公开 payload，提交后不再读取事件列表；无 wire/ALPN/schema/依赖改动）。工作区含 HOST-19～HOST-57 未提交改动；未提交、未推送。

## 1. 目标与边界

- `HostingRepository::save_remote_request_with_event` 返回 `Result<Option<u64>, HostingError>`：新插入返回事件 ID（SQLite `last_insert_rowid()`），幂等重放返回 `None` 不重复写事件，冲突/非法仍不写任一表；
- `AppService::save_hosting_platform_access_and_request` 返回 `AppResult<Option<HostingEvent>>`：新增时补全事件 ID 并 `validate_stored`，重放返回 `None`；
- `process_hosting_remote_ops_request` 的 `PlatformEventsRead` 在保存前调用 `hosting_platform_events` 预读（仍校验平台运营授权与 `event_limit`）；预读失败直接返回错误且不写 replay/审计；保存后将返回的已存事件在内存附加到未满 `event_limit` 的事件列表构造 payload；若意外 `None` 返回内部错误 `HOSTING_REMOTE_EVENT_NOT_PERSISTED`，不伪造成功；
- 保留限制：仍仅单进程操作锁内串行；其他进程/本地事件并发插入与预读间仍可能有非事务快照差异；事件读取/内容读取/带宽扣减与 replay/审计仍不在同一 SQLite 事务；跨进程并发、真实断电/kill -9、崩溃注入、ENOSPC/EIO、真实双机故障/弱网/容量、独立安全审计仍 `NOT_RUN`；
- 不修改 `hosting.sqlite` schema（仍 v2）、r2/X101/`Envelope`/ALPN/依赖；平台远程控制仍 `DRAFT_NOT_FROZEN`/`NOT_FROZEN`。

## 2. 红灯（test-first）

在 `crates/asend-core/tests/hosting_remote_ops.rs` 增加故障注入 repository（仅测试内）与两项测试：

- `remote_events_read_fault_after_atomic_save_keeps_success_payload_and_single_audit`：注入“原子保存后 list_events 失败”，旧实现保存后读事件失败返回 Unavailable（且留下无 payload replay）；
- `remote_events_read_precheck_failure_persists_neither_replay_nor_audit`：注入“首次 list_events 失败”，旧实现先保存后读失败留下 replay+审计。

修复前两项均失败退出 **101**（`evidence/HOST-58/red-events-window.log`）。

## 3. 最小实现

- kernel `HostingRepository::save_remote_request_with_event` 返回 `Option<u64>`；
- store-sqlite `HostingManager` 事务内记录事件 INSERT 的 `last_insert_rowid()`，提交后返回 `Some(event_id)`；既有记录 replay 校验通过返回 `None`；内存合同测试实现同步并断言新插入返回 ID、重放返回 `None`；
- core `save_hosting_platform_access_and_request` 返回已存 `HostingEvent`（`validate_stored`），`save_hosting_member_retrieval` 兼容 `map(|_| ())`；
- core `process_hosting_remote_ops_request` 改为预读事件→原子保存→内存构造 payload（`event_limit` 语义保持：未满追加当前事件，已满不追加）；
- 新增 `docs/adr/ADR-019-hosting-remote-events-precheck-payload.md`、评审记录第 15 节、architecture 守卫（45 项）。

## 4. 验证结果

- 修复后 `hosting_remote_ops` **7 passed**（含两项故障注入：保存后故障仍成功返回含 `PLATFORM_EVENTS_READ` payload 且 replay 1 条/审计 1 条；预读故障不持久化 replay/审计）；
- `hosting_remote_member` **6 passed**（`core-regression.log`）；
- store `hosting_contract` **5 passed**、`hosting_replay` **2 passed**（`store-regression.log`），core `hosting_migration` **4 passed**（`migration-regression.log`）；
- CLI `hosting_remote_ops_cli` **1 passed**、`hosting_member_retrieve_cli` **1 passed**（`cli-regression.log`）；
- architecture **45 passed**（`architecture.log`）；
- `fmt`、`clippy -D warnings`、`openspec validate --all --strict`（127 passed）、`git diff --check` 通过；
- 新网络 `10.0.0.142` 真实双机回归（`evidence/HOST-58/run-real`）：HOST-42 PASS、HOST-43 PASS（SAVED/落盘 SHA-256 `e6ee3d87...f0de`/账本重放不变）、HOST-44 PASS、HOST-43 撤销后重放 `HOSTING_ASSIGNMENT_REVOKED` 且账本不变；无残留隧道/服务；
- 全量 `./scripts/ci-check.sh` 退出 **0**：122 个 cargo test result、**458 passed / 0 failed**，脚本自检通过，openspec **127 passed**（`evidence/HOST-58/ci-check.log`、`ci-check.exit`）。

## 5. 边界与回退

- Windows 客户端包仍为 HOST-55 构建；HOST-58 改动在 Linux 服务端生效，客户端协议/CLI 行为不变；如需 Windows 作为远程服务端需后续刷新包。
- 跨进程/本地事件并发快照差异、断电/kill -9、ENOSPC/EIO、弱网/容量、独立实现/安全审计、平台远程写/接管/租约回收仍 `NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 未勾选。
- 回退：删除 ADR-019、`evidence/HOST-58.md`、`evidence/HOST-58/`、故障注入测试与 architecture 守卫；将 `save_remote_request_with_event`/`save_hosting_platform_access_and_request` 返回类型还原为 `()`，还原保存后读事件逻辑与内存/store 合同增补；还原 WORK/计划/评审增补；不触碰既有 schema、历史证据或 `evidence/UI-GUIDE-01/`。
