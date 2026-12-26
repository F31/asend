# HOST-01 托管领域模型与独立 `hosting.sqlite` 端口/适配器

2026-12-26，任务 **HOST-01**（按 `openspec/changes/m1-hosting-grant/implementation-plan.md` 顺序；承接 HOST-00）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有产品领域/SQLite 适配/测试/架构守卫改动；未提交、未推送。

## 1. 目标与边界

只实现托管领域模型、校验、持久化端口与独立 SQLite 适配器，不实现应用服务/双层授权流程/租约状态机/配额健康/内容复制/UI/平台远程控制；不改既有 `messages.db`/`files.sqlite` schema，不新增外部依赖/网络/UI 依赖。

## 2. 红灯（先写失败测试）

1. `crates/asend-kernel/tests/hosting_domain.rs`：导入托管领域类型/错误/config 常量与校验断言；实现前 `cargo test -p asend-kernel --test hosting_domain --locked --offline` 退出 **101**（缺少 hosting 模块/导出），日志 `evidence/HOST-01/red-kernel-domain.log`。
2. `crates/asend-store-sqlite/tests/hosting_contract.rs`：内存适配器与 SQLite 同合同、独立 schema/损坏/未知版本/只读/租户隔离/跨租户引用拒绝测试；实现前 `cargo test -p asend-store-sqlite --test hosting_contract --locked --offline` 退出 **101**（缺少 `HostingManager`/`SqliteHostingFactory`），日志 `evidence/HOST-01/red-sqlite-contract.log`。

## 3. 实现内容

- **kernel 纯领域与端口**（`crates/asend-kernel/src/hosting.rs`）：
  - `HostingError`（请求/授权/撤销/过期/冲突/revision/generation/租约/租户/接管/容量/只读/队列/schema/存储错误）。
  - `HostingProviderKind`（self_hosted/platform）、节点/授权/分配/租约/对象/副本/事件状态枚举及严格 `parse`/`as_str`。
  - `HostingTenantScope`（Any/SelfHosted/Tenant，拒绝零 tenant）。
  - `HostNode`、`HostingGrant`、`HostingAssignment`、`HostingLease`、`HostedObject`、`HostedReplica`、`HostingEvent` 与 `HostingCapabilities`，所有结构体 `deny_unknown_fields`，提供纯 `validate`/`validate_draft`/`validate_stored`：非零 ID/端点/摘要、有效主体、provider/tenant 一致、操作 ID/时间/revision 约束、动作/能力白名单与去重、双层授权类型形状、Active/Graded 分配必须有租约、Blocked 租约必须有原因、对象 Preparing/Hosted/Published 副本校验状态约束、副本/事件结果码与脱敏边界。
  - `HostingRepository` 端口（节点/授权/分配/租约/对象/副本 save/load/list、事件 append/list）与 `HostingFactory`（可写/只读打开）；`HOSTING_MAX_EVENT_PAGE=200`。
  - `config.rs` 新增 `HOSTING_SCHEMA_VERSION=1`、`HOSTING_DB_FILE="hosting.sqlite"`；`lib.rs` 导出；`domain.rs` 为 `Subject` 增加 serde 序列化以支持领域对象严格哈希/校验。
- **SQLite 适配器**（`crates/asend-store-sqlite/src/hosting_manager.rs`、`lib.rs`）：
  - 独立 `hosting.sqlite` schema v1（`hosting_nodes`、`hosting_grants`、`hosting_assignments`、`hosting_leases`、`hosted_objects`、`hosted_replicas`、`hosting_events`、`hosting_operations` 及查询索引），不改既有消息/文件库。
  - `HostingManager::open` / `open_with_queue_capacity` / `open_read_only`，有界 `SqliteWriter` 单工作线程短事务 + `SqliteReader` 只读查询；只读写方法统一返回 `ReadOnly`。
  - 每次写入在同一事务内校验领域、不可变字段、revision 递增（新建必须 1，更新必须 existing+1）、节点实例代次不倒退、操作 ID 全局唯一与请求哈希幂等重放/异参 `OperationConflict`；`hosting_operations` 记录 entity kind/id/请求哈希。
  - 跨租户引用拒绝：授权/分配引用节点、租约引用分配、对象引用分配、副本引用对象时校验租户一致（租户不一致 `TenantMismatch`）；对象组必须与分配组一致；所有 list 支持 `Any/SelfHosted/Tenant` 过滤；事件按租户过滤并 SQL `LIMIT 1..=200`。
  - 损坏文件/未知或部分 schema 拒绝且不改写；只读打开不建表、拒绝写入。
  - `SqliteHostingFactory`（`from data_dir` / `from_path`）提供可写/只读工厂端口。
- **测试/架构守卫**：
  - 新增 `hosting_domain.rs` 4 项测试：枚举/配置/能力；有效模型与 tenant scope；无效身份/租户/授权/时间；无效状态不变量。
  - 新增 `hosting_contract.rs` 3 项测试：内存与 SQLite 同合同（节点/授权/分配/租约/对象/副本 CRUD、操作幂等/冲突、revision/不可变字段/代次、租户过滤与跨租户拒绝、事件顺序/limit）；独立 schema/未知版本/损坏/部分 schema 拒绝且文件不变、不创建 messages/files 库；只读读取与拒绝写入/文件不变/工厂打开。
  - `asend-core/tests/architecture.rs` 新增 `hosting_domain_stays_pure_and_adapter_owns_bounded_storage`：kernel 无 SQLite/网络/文件系统/SQL 记号；adapter 持有 `SqliteWriter`/只读打开/Immediate 事务/schema/无旧迁移；config/lib 导出检查。

## 4. 验证结果

- `cargo fmt --all -- --check`：退出 **0**。
- `cargo test -p asend-kernel --test hosting_domain --locked --offline`：退出 **0**，**4 passed**（`evidence/HOST-01/kernel-domain.log`）。
- `cargo test -p asend-store-sqlite --test hosting_contract --locked --offline`：退出 **0**，**3 passed**（`evidence/HOST-01/sqlite-contract.log`）。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**23 passed**（`evidence/HOST-01/architecture.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-01/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**；**83 个测试结果合计 317 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-01/ci-check.log`、`ci-check.exit`）。
- `git diff --check`：退出 **0**。

## 5. 未测项（NOT_RUN）

- HOST-02+：应用服务、设备+群委派交集/运行许可、操作认证、实际租约状态机迁移/接管隔离、配额/ENOSPC、撤销/清理、托管内容复制/取件、桌面/CLI UI、平台租户运营/SLA/审计、远程平台控制面均未实现。
- `HostingRepository::list_*` 目前返回完整筛选结果（事件已有 limit），尚未分页/上限；在大规模授权/对象数据下的性能与有界响应归后续应用/接口卡验收。
- 本轮仅内存/SQLite 合同、真实 SQLite 文件与架构/CLI 检查；真实双机/断电/弱网/Windows/macOS/Android/iOS/Tauri 等环境项继续 `NOT_RUN`。
- 现有 `messages.db`/`files.sqlite` 未改动，`hosting.sqlite` 尚未接入 `AppService`/desktop serve/CLI 入口；无现有数据库迁移。

## 6. 回退方式

删除 `crates/asend-kernel/src/hosting.rs`、`crates/asend-kernel/tests/hosting_domain.rs`、`crates/asend-store-sqlite/src/hosting_manager.rs`、`crates/asend-store-sqlite/tests/hosting_contract.rs`；还原 `asend-kernel/src/{config.rs,domain.rs,lib.rs}`、`asend-store-sqlite/src/lib.rs`、`asend-core/tests/architecture.rs`、`openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录；删除 `evidence/HOST-01/`、`evidence/HOST-01.md`。无已有数据/数据库 schema 变更（如已创建 `hosting.sqlite` 可直接删除）；不改 `messages.db`/`files.sqlite`，不触碰既有证据/`evidence/UI-GUIDE-01/`。

## 7. 下一步

按计划执行 **HOST-02**：先写失败测试，实现设备允许、群委派、运行许可双层交集、过期/撤销/revision/代次/租户与非授权群操作者拒绝、应用服务幂等与桌面/CLI 受控入口；仍不实现 HOST-03+ 租约/配额/内容/UI/平台运营。本轮单卡停止，不自动提交、不推送。
