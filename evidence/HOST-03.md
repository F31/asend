# HOST-03 托管分配、持久化租约、单写代次与迁移状态机

2026-12-26，任务 **HOST-03**（按 `openspec/changes/m1-hosting-grant/implementation-plan.md` 顺序；承接 HOST-02）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有核心应用服务/启动恢复/测试/架构守卫改动；未提交、未推送。

## 1. 目标与边界

在 HOST-02 双层授权基础上实现托管分配与持久化租约：从有效运行许可创建分配；获取/续期/冻结/暂存/激活/开始对账/完成对账；每次写入必须持有 assignment 当前 lease 且 `writer_generation` 一致、租约有效、状态为 Held；旧代次/无租约/冻结期/暂存期/激活待对账/已过期/未证明旧主隔离的强制接管全部拒绝；提供启动/重启恢复孤立租约、续期部分写入与部分激活切换。

未实现 HOST-04+ 的配额容量/ENOSPC 准入与健康投影、撤销清理 API、内容复制/发布/取件、桌面/CLI 分配与租约动作入口（各动作目前经 AppService 与测试验证，HTTP/CLI/UI 入口留在 HOST-04/07）、平台运营/远程控制面。

## 2. 红灯（先写失败测试）

新增 `crates/asend-core/tests/hosting_migration.rs`：真实 DataDir + `hosting.sqlite` + `AppService`；覆盖分配创建/许可校验、租约获取/续期/冻结/暂存/隔离证明/激活/对账完成、单写/旧代次/无租约/冻结期/待对账写入拒绝、租约过期拒绝、重启恢复。实现前 `cargo test -p asend-core --test hosting_migration` 退出 **101**（缺方法/请求类型），日志 `evidence/HOST-03/red-core-migration.log`。

测试调试说明：首次实现后测试夹具把 `TestClock` 的 MutexGuard 作为方法参数临时值跨过 `AppService` 内部再次获取同一锁导致测试线程死锁（非产品逻辑失败）；改为先读取时间到局部变量后重跑通过，未改产品以绕过测试。

## 3. 实现内容

- **核心应用服务**（`crates/asend-core/src/app/hosting.rs`、`app/mod.rs`）：
  - 新增请求/结果：`HostingAssignmentCreateRequest`、`HostingLeaseAcquireRequest`、`HostingLeaseRenewRequest`、`HostingLeaseFreezeRequest`、`HostingLeaseStageRequest`、`HostingLeaseActivateRequest`、`HostingLeaseReconcileRequest`、`HostingLeaseOutcome`、`HostingWriterAuthorization`。
  - `create_hosting_assignment`：要求有效 `RuntimePermit` 且包含 `storage` 动作（每次经 `authorize_hosting_action` 复核）、调用者是活跃群成员且为 permit issuer、节点可用；分配 quota/actions/tenant 来自 permit，创建 Preparing 分配（`writer_generation=1`、无 lease），确定性 ID 幂等重放/异参 `OPERATION_CONFLICT`；配额或保留期不足返回 `HOSTING_CAPACITY_INSUFFICIENT`/无效请求。
  - `acquire_hosting_lease`：要求调用者活跃群成员、assignment 为 Preparing 且无 lease；创建 `Held` 租约（owner=assignment.node_id、writer_generation=1、到期必须未来），先持久化 lease 再原子更新 assignment 为 Active/绑定 lease/lease_until；确定性 ID 与重放恢复部分写入；已有非当前 lease 返回 `HOSTING_LEASE_CONFLICT`。
  - `renew_hosting_lease`：仅当前 Held 活跃 lease 可续期；校验期望 revision（`HOSTING_VERSION_CONFLICT`）、租约未过期（`HOSTING_LEASE_EXPIRED`）、租户一致；更新 lease（renewed/expires/revision+1）后同步 assignment lease_until；幂等重放检测。
  - `freeze_hosting_lease`：仅当前 Held lease 可冻结为 Frozen；冻结后写入与续期拒绝；校验 revision/过期。
  - `stage_hosting_lease`：仅 assignment 当前 lease 已 Frozen 且 revision 匹配时可创建新代次 `Staged` 租约（writer_generation+1，owner 必须为同 assignment node；HOST-03 不同节点迁移不开放）；同一 assignment 已存在 Staged/Activated/Reconciling 租约时拒绝并发迁移。
  - `activate_hosting_lease`：必须先显式提供 `old_writer_isolated=true`，否则 `HOSTING_TAKEOVER_BLOCKED` 且不切换；要求新 lease 为 Staged、revision 匹配、未过期，旧 lease 为 Frozen 且 generation 更低，assignment 仍绑定旧 lease；先持久化新 lease 为 Activated，再切换 assignment 到新 lease/新 generation；旧 lease 仍 Frozen。
  - `begin_hosting_reconcile` / `complete_hosting_reconcile`：新 lease 从 Activated→Reconciling→Held；待对账期间写入仍拒绝；校验 revision/过期/assignment 绑定。
  - `authorize_hosting_write`：校验 assignment Active、lease 为 assignment 当前 lease、租户一致、writer_generation 与双方匹配、lease 状态 Held（Frozen/Staged/Activated/Reconciling→`HOSTING_LEASE_CONFLICT`，Blocked→`HOSTING_TAKEOVER_BLOCKED`）、lease/assignment 未过期（`HOSTING_LEASE_EXPIRED`）；返回当前 authorization。
  - `recover_hosting_state`：启动/重启恢复：Preparing 分配发现有效 Held 孤立租约→采用为 Active；Active 分配当前 Held lease 到期与 assignment 不一致→同步 lease_until；assignment 仍绑定 Frozen 旧 lease 且存在更高代次 Activated 新 lease→切换 assignment；assignment 当前 lease 缺失→标记 Blocked；确定性恢复操作 ID 避免重放冲突。
  - 新增错误码：`HOSTING_ASSIGNMENT_NOT_FOUND`、`HOSTING_LEASE_NOT_FOUND`、`HOSTING_LEASE_CONFLICT`、`HOSTING_LEASE_EXPIRED`、`HOSTING_TAKEOVER_BLOCKED`。
- **启动恢复接入**：
  - 桌面 `server.rs` 在 `recover_operations()` 后调用 `recover_hosting_state()`，失败拒绝启动并写 last_error 路径日志。
  - 桌面 `state.rs`/CLI `open_app` 对可写数据目录打开 `hosting.sqlite`；只读数据目录若存在 `hosting.sqlite` 则只读打开、不存在则使用 `UnavailableHostingRepository`，避免既有 `desktop --data-dir`/CLI `group-show` 因缺少 hosting 库回归。
  - CLI `open_app` 现返回 `Result<AppService,String>` 并适配调用点；移动端保持只读 UnavailableHostingRepository。
- **测试/架构守卫**：
  - `hosting_migration.rs` 2 项真实 SQLite 测试（完整迁移/单写/过期与重启恢复）。
  - `architecture.rs` 扩展 hosting 守卫，断言核心应用包含分配/租约/单写授权/恢复方法与 `HOSTING_TAKEOVER_BLOCKED`；架构测试 24 项。

## 4. 验证结果

- `cargo fmt --all -- --check`：退出 **0**。
- `cargo test -p asend-core --test hosting_migration --locked --offline`：退出 **0**，**2 passed**（`evidence/HOST-03/core-migration.log`）：
  - 真实 fixture 创建节点/设备许可/群委派/运行许可；非成员创建分配拒绝；有效分配 Preparing/幂等；缺 permit 404；获取租约 Active/Held/写通过/幂等；旧 generation 写入 `HOSTING_GENERATION_STALE`；无租约写入 `HOSTING_LEASE_NOT_FOUND`；续期/旧 revision `HOSTING_VERSION_CONFLICT`；未冻结 stage 拒绝；冻结后写入/续期拒绝；stage 新代次 Staged/assignment 仍旧；未隔离证明 activate 拒绝 `HOSTING_TAKEOVER_BLOCKED` 且无切换；隔离后 activate 切换新 lease/新 generation、旧 lease 仍 Frozen 且拒绝；Activated/Reconciling 写入拒绝；完成对账后新代次写入通过；推进时钟后写入/续期 `HOSTING_LEASE_EXPIRED`。
  - 重启恢复测试：孤立 Held 租约被 Preparing 分配采用；lease 续期部分写入后同步 assignment lease_until；Frozen 旧 + Activated 新 lease 的部分激活被恢复切换到 Activated 且写入仍待对账；旧 lease 拒绝。
- `cargo check --workspace --all-targets --locked --offline`：退出 **0**（`evidence/HOST-03/cargo-check.log`）。
- HOST-01/HOST-02 回归：hosting domain/store/core grants/desktop grants 在 `ci-check` 全通过。
- `architecture`：**24 passed**（`evidence/HOST-03/architecture.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-03/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**；**86 个测试结果合计 323 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-03/ci-check.log`、`ci-check.exit`）。
- `git diff --check`：退出 **0**。

## 5. 未测项（NOT_RUN）

- HOST-04+：配额容量准入/ENOSPC、健康投影、撤销/过期清理 API、内容副本/发布/取件、桌面/CLI 分配与租约动作入口、UI 向导、平台运营/租户真实部署/审计、远程控制面均未实现。
- HOST-03 迁移仅支持同一 assignment/节点内 writer_generation 代次切换（不同节点迁移、跨 assignment 迁移、真实多节点接管未实现/未测）。
- 租约阻塞 `Blocked` 状态已支持写入拒绝，但尚无独立人工阻塞/解除阻塞 API；未隔离激活直接拒绝且保留 Staged，不自动标 Blocked。
- 真实双机/断电/弱网/Windows/macOS/移动真机/Tauri 仍 `NOT_RUN`；真实操作系统进程隔离/时钟回拨/系统休眠唤醒未演练。

## 6. 回退方式

删除 `crates/asend-core/tests/hosting_migration.rs`、`evidence/HOST-03/`、`evidence/HOST-03.md`；还原 `crates/asend-core/src/app/{hosting.rs,mod.rs}` 的 HOST-03 请求/方法/导出、`crates/asend-core/tests/architecture.rs` 对应守卫增补、`crates/asend-desktop/src/{server.rs,state.rs}` 启动恢复与只读 hosting 打开、`crates/asend-cli/src/main.rs` open_hosting/只读 fallback、`openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录；删除本轮新增测试日志。无既有数据迁移；`hosting.sqlite` 中已产生的分配/租约记录可直接删除；不触碰既有消息/文件库与 `evidence/UI-GUIDE-01/`。

## 7. 下一步

按计划执行 **HOST-04**：先写失败测试，实现配额/容量准入（`F ≥ R+B+H`、ENOSPC/只读/来源不可达/未校验副本拒绝）与诚实 `GET /api/v1/hosting` 健康投影（检查项分项、原因码、不伪造可用/保存）；不实现 HOST-05+ 撤销清理/内容/UI/平台运营。本轮单卡停止，不自动提交、不推送。
