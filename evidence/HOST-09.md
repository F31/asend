# HOST-09 平台运营工具与远程控制契约草案

2026-12-26，任务 **HOST-09**（按 `openspec/changes/m1-hosting-grant/implementation-plan.md` 顺序；承接 HOST-08）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 kernel/core/CLI/契约文档/架构守卫改动；未提交、未推送。

## 1. 目标与边界

在远程控制面未冻结前，完成本地、只读优先的平台运营工具与审计闭环，并产出待评审契约草案：

1. **平台运营只读视图**：租户隔离读取公开状态、配额、租约、授权摘要、审计摘要与结果码；不读取/导出内容正文、密钥、口令、令牌、剪贴板、完整敏感路径或内部 `storage_ref`。
2. **访问审计**：本地平台运营 `status`/`events` 查询追加固定结果码审计事件（`PLATFORM_STATUS_READ`/`PLATFORM_EVENTS_READ`），事件记录独立 `service_subject`、`tenant_id`、公开目标与时间。
3. **只读导出**：`hosting-platform-export` 仅只读打开数据目录，输出 `write_performed=false` 的公开快照与脱敏事件；不修改数据库字节、不追加审计。
4. **远程控制契约草案**：新增 `docs/contracts/hosting-platform-remote-control-contract.md`，状态 `DRAFT_NOT_FROZEN`；明确 mTLS/服务主体租户绑定/幂等重放/revision/generation/old_writer_isolated/SAVED 屏障/禁止 r2 帧、Envelope 与 X101 注入/loopback token 不作远程认证/独立审批路径/默认关闭/冻结检查清单与 `NOT_RUN`。
5. **不修改协议/不新增网络入口**：协议 crate 无改动；CLI 平台运营工具无网络导入；真实远程平台节点、公网入口、强制接管、独立审批路径保持未实现/`NOT_RUN`。

## 2. 红灯（先写失败测试）

- **core**：新增 `crates/asend-core/tests/hosting_platform_ops.rs`（2 项），实现前退出 **101**（缺平台运营快照/访问审计类型与方法；`evidence/HOST-09/red-core-ops.log`）。
- **CLI**：新增 `crates/asend-cli/tests/hosting_platform_ops_cli.rs`，未识别 `hosting-platform-status` 走 usage/退出 2（`evidence/HOST-09/red-cli-ops.log`）。
- **architecture**：新增契约/CLI/协议守卫，`include_str!` 缺少契约文件导致编译失败退出 **101**（`evidence/HOST-09/red-architecture-contract.log`）。

## 3. 实现内容

### 3.1 kernel

- `crates/asend-kernel/src/config.rs`：新增 `HOSTING_REMOTE_CONTROL_STATE = "NOT_FROZEN"`。
- `crates/asend-kernel/src/hosting.rs`：
  - `HostingEventKind::PlatformAccess`（`platform_access`）；
  - `HostingTargetKind::Platform`（`platform`）。
  - `hosting_events` 为既有 TEXT 字段，无 schema 迁移。

### 3.2 core 平台运营与审计

`crates/asend-core/src/app/hosting.rs` 新增：

- `HostingPlatformAccessAction::{StatusRead, EventsRead}`（固定结果码 `PLATFORM_STATUS_READ` / `PLATFORM_EVENTS_READ`）。
- `HostingPlatformLeaseSummary`（公开 lease ID/assignment/node/代次/状态/到期/revision/是否过期）。
- `HostingPlatformAuditSummary`（包含事件数与去重结果码列表）。
- `HostingPlatformOpsSnapshot`：`tenant_id`、`service_subject`、`data_location`、`checked_at_ms`、租户隔离 `health`、公开 `leases`、`audit`、`audit_events`，以及诚实字段：
  - `remote_control_contract = "NOT_FROZEN"`
  - `remote_control_enabled = false`
  - `content_bytes_accessible = false`
  - `bypasses_user_grants = false`
  - `force_takeover_enabled = false`
- `record_platform_operator_access(caller, tenant_id, action)`：校验平台运营授权（启用 + tenant 匹配 + 配置服务主体），追加 `PlatformAccess` 事件；事件包含 `actor=service_subject`、`service_subject`、`target_kind=platform`、`target_id=tenant_id`、固定 `result_code`、`tenant_id`、时间；不含操作 ID/路径/正文。
- `hosting_platform_ops_snapshot(caller, tenant_id, event_limit)`：校验授权与 1..=200 事件上限，租户隔离读取 health/leases/events，仅返回公开元数据和摘要；不加载 `hosting-objects` 字节、不暴露 `storage_ref`。
- `crates/asend-core/src/app/mod.rs` 导出新增类型。

### 3.3 CLI 平台运营命令

`crates/asend-cli/src/hosting_cli.rs` 新增、`main.rs` 接入：

- `hosting-platform-status`：显式平台 CLI 参数 + 运营者 `--domain/--peer`；可写数据目录；写入 `PLATFORM_STATUS_READ` 访问审计后输出公开状态、配额/已用、租约状态、授权摘要、审计摘要/结果码与诚实远程控制/内容访问/绕过/强制接管标志。
- `hosting-platform-events`：可写数据目录；写入 `PLATFORM_EVENTS_READ` 审计并按租户输出脱敏事件（id/kind/result/actor/service_subject/target/tenant/at_ms）。
- `hosting-platform-export`：**只读**打开数据目录（`DataDir::open_read_only`），输出 `asend-hosting platform-export format=1 write_performed=false ...` 以及公开 item/lease/grant/event 行；不写数据库、不追加审计、不包含正文/路径/`storage_ref`。
- 三个命令无 `TcpStream`/`TcpListener`/`std::net` 使用；默认平台配置仍关闭，非配置服务主体/禁用配置显式拒绝。

### 3.4 远程控制契约草案

新增 `docs/contracts/hosting-platform-remote-control-contract.md`，状态 **DRAFT_NOT_FROZEN**，包含：

- 默认关闭、禁止修改 r2 帧/Envelope/X101、loopback token 不作远程认证、不得将本机回环 API 暴露公网；
- 独立 `service_subject`/`tenant_id`/`instance_generation` 绑定与服务主体不复用群主/设备所有者凭据；
- mTLS/端点固定/绑定撤销/专用通道待冻结要求；
- 逻辑请求/响应字段（wire 编码未定义）、幂等 `operation_id`/请求摘要/replay/期限/revision/`writer_generation`/`instance_generation`；
- 抢旧主必须证明 `old_writer_isolated=true`，否则保持 `BLOCKED`；
- 取件 `member_saved=false`/`FILE_COMMIT_BARRIER_REQUIRED`，不能推断 `SAVED`；
- 租户隔离、审计脱敏、内容正文/密钥不进入导出、运维接管需独立审批与审计（当前未实现）；
- 冻结检查清单全部 `NOT_RUN` 与默认关闭/可逆退出。

### 3.5 测试与架构守卫

- 新增 `crates/asend-core/tests/hosting_platform_ops.rs`（2 项）。
- 新增 `crates/asend-cli/tests/hosting_platform_ops_cli.rs`（1 项，真实 CLI + SQLite 字节对比）。
- 扩展 `crates/asend-core/tests/architecture.rs`：
  - HOST-09 方法/类型/结果码/CLI 命令守卫；
  - CLI 平台运营无网络导入；
  - 契约关键边界与状态守卫；
  - 协议 crate 不得注入平台控制（`hosting_platform`/`HOSTING_PLATFORM`/`PlatformControl`）。

## 4. 验证结果

- `cargo fmt --all -- --check`：退出 **0**。
- `cargo test -p asend-core --test hosting_platform_ops --locked --offline`：退出 **0**，**2 passed**（`evidence/HOST-09/core-platform-ops.log`）：
  - 平台运营快照公开字段/租户隔离/无 `storage_ref`/无内容/无源路径；`StatusRead`/`EventsRead` 审计事件含 actor/service_subject/tenant/target；错租户/错主体/禁用/非法 limit 拒绝且不新增事件；
  - 平台运营快照不启用强制接管，平台服务主体仍被拒绝 `activate_hosting_lease`（`HOSTING_PLATFORM_SERVICE_SUBJECT_FORBIDDEN`）。
- `cargo test -p asend-cli --test hosting_platform_ops_cli --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-09/cli-platform-ops.log`）：
  - 真实平台 setup 后 `hosting-platform-status` 输出租户/服务主体/数据位置/状态/配额/租约/授权/审计结果码与诚实标志，无敏感正文/源路径/`storage_ref`；
  - `hosting-platform-events` 输出 `PLATFORM_STATUS_READ`/`PLATFORM_EVENTS_READ` 访问审计与 `service=...`；
  - `hosting-platform-export` 只读成功，输出 `format=1 write_performed=false`、公开数据与既有事件，`hosting.sqlite` 字节前后完全一致；
  - 错运营主体退出 1 且报 `HOSTING_PLATFORM_OPERATOR_UNAUTHORIZED`；另一配置租户导出为空隔离视图（`items=0/grants=0/leases=0` 且无租户 A 审计/内容）；默认禁用退出 1 `HOSTING_PLATFORM_DISABLED`；非法参数退出 2。
- 回归：
  - core：`hosting_platform` 3 passed；
  - CLI：`hosting_platform_cli` 1 passed、`hosting_cli` 1 passed；
  - store：`hosting_contract` 3 passed；
  - desktop：`hosting_platform` 1 passed、`hosting_health` 1 passed；
  - `architecture` **25 passed**。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-09/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**；**97 个测试结果合计 349 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-09/ci-check.log`、`ci-check.exit`）。
- 前端行为回归：`v04_info.mjs` 退出 **0**（41 检查 ok）、`frontend_contract.mjs` 退出 **0**。
- 协议目录 `git diff --name-only -- crates/asend-protocol` 为空（未修改协议）。
- `git diff --check`：退出 **0**。

## 5. 未测项（NOT_RUN）

- 远程控制面 wire/协议未冻结且未实现；真实远程平台节点、跨机公网、独立平台进程、独立实现与安全评审均为 `NOT_RUN`。
- 平台运营强制接管、租约回收、运维排障的独立审批/审计路径未实现；平台服务主体仍被拒绝，旧主未隔离仍保持 `BLOCKED`。
- 真实平台运营人员身份/审批模型、真实多租户部署、数据加密、保留期与运维访问演练未执行。
- 只读 `hosting-platform-export` 为保持数据库字节不变而不追加访问审计；仅 `status`/`events` 写访问审计，平台业务事件携带 `service_subject`。若未来要求导出也写访问审计，需独立追加式审计汇。
- 平台清理仍只更新受控元数据，不物理删除 `hosting-objects` 字节，不验证/不声称删除用户本地或其他设备副本。
- 真实断电/满盘/弱网、Windows/macOS 真机、移动、Tauri/WebView、时钟回拨/休眠唤醒仍 `NOT_RUN`。

## 6. 回退方式

删除：

- `crates/asend-core/tests/hosting_platform_ops.rs`
- `crates/asend-cli/tests/hosting_platform_ops_cli.rs`
- `docs/contracts/hosting-platform-remote-control-contract.md`
- `evidence/HOST-09/`、`evidence/HOST-09.md`

还原：

- `crates/asend-kernel/src/{config.rs,hosting.rs}` 远程控制状态常量与 `PlatformAccess`/`Platform` 枚举
- `crates/asend-core/src/app/{hosting.rs,mod.rs}` 平台运营类型/快照/访问审计与导出
- `crates/asend-cli/src/{hosting_cli.rs,main.rs}` 三个平台运营命令与分发
- `crates/asend-core/tests/architecture.rs` HOST-09 守卫
- `openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录

无既有 `messages.db`/`files.sqlite` schema 迁移；未改协议/网络，不触碰既有消息/文件库与 `evidence/UI-GUIDE-01/`。

## 7. 下一步

按计划执行 **HOST-10**：端到端/故障/容量证据收口（真实双进程/可用双机/重启/满盘/撤销/浏览器；ND 与附件25 逐项记录 PASS/FAIL/NOT_RUN）；不自动提交、不推送。
