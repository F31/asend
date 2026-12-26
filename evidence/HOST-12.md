# HOST-12 资源账本与带宽上限约束（ND42 本地模型）

2026-12-26，任务 **HOST-12**（HOST-11 后的本地补齐卡；补齐 ND42 的持久化资源账本与授权带宽上限语义）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 kernel / store-sqlite / core / CLI 改动与测试；未提交、未推送。

## 1. 目标与边界

按 D02 P41/P43/P44、ADR-006 第 7/8 条与 cases101 ND42 补齐本地模型：

1. **持久化存储账本**：托管副本落盘验证后计入 assignment `used_bytes` 账本；配额准入、健康投影、导入/复制幂等重放、清理释放与恢复修复均以该账本为准，不因重试重复计数，不在配额已满时错误拒绝幂等重放。
2. **持久化带宽账本**：取件在内容与摘要校验后，按当前有效 `device_allow`、`group_delegation`、`runtime_permit` 授权分别写入固定 1 秒窗口账本，额度为 `bandwidth_limit_bps / 8` 字节/秒；多授权同时约束（取交集最小上限），超限返回 `HOSTING_BANDWIDTH_LIMIT_EXCEEDED`，不自动扩容、不降级到其他授权/来源。
3. **重启/时钟边界**：账本落盘到 `hosting.sqlite`，重新打开适配器后同窗口仍需受限；窗口推进后重置；墙钟回拨返回 `HOSTING_BANDWIDTH_WINDOW_INVALID`，不放宽窗口；幂等重放不依赖宿主时钟漂移。
4. **明确不覆盖**：真实网络传输限速/背压分发、多节点/多租户容量、万人群容量演练与附件25 实机故障演练仍 `NOT_RUN`；本轮不修改原生 r2 协议或既有 `messages.db`/`files.sqlite` schema。

## 2. 红灯与实现

### 红灯

- 新增 `crates/asend-core/tests/hosting_resource_ledger.rs` 2 项（ND42 存储账本/配额/重放/恢复/清理；ND42 带宽账本/重启/窗口/时钟回拨），实现前退出 **101**（缺 `HostingResourceScope`/`HostingResourceLedger`/`hosting_resource_ledger_id` 与 `HostingRepository` 账本端口，`evidence/HOST-12/red-resource-ledger.log`）。
- 首次实现后实现确定性时钟漂移重放测试（导入后宿主时钟回拨 500ms 再重放），旧逻辑仍返回 `OPERATION_CONFLICT`，记录 `evidence/HOST-12/red-replay-clock-drift.log`；随后修正幂等匹配不依赖当前时钟。
- 定向运行真实 CLI 时曾观察到一次宿主墙上时钟漂移下的 replay `OPERATION_CONFLICT`（随后修复；确定性红灯见上）；另一次定向 CLI 日志记录的是新增 `used_bytes` 断言在当时 CLI 输出尚未包含该字段的真实失败（`evidence/HOST-12/cli-hosting-rerun.log`），已补齐 CLI 状态输出后通过。

### 实现

`crates/asend-kernel/src/{hosting.rs,config.rs}`：

- 新增 `HostingResourceScope::{AssignmentStorage, GrantBandwidth}`、`HostingResourceLedger` 纯领域校验（storage 无窗口、bandwidth 需窗口且不晚于更新时刻、revision/时间戳/非零范围）与确定性 `hosting_resource_ledger_id(scope, scope_id)`。
- `HostingRepository` 新增 `load_resource_ledger` / `save_resource_ledger` 端口；`config` 新增 `HOSTING_BANDWIDTH_WINDOW_MS=1000`。

`crates/asend-store-sqlite/src/{hosting_manager.rs,tests/hosting_contract.rs}`：

- `hosting.sqlite` v1 新增 `hosting_resource_ledger` 表（`ledger_id` 主键、`scope_kind/scope_id/tenant_id/window_started_ms/used_bytes/revision/created_ms/updated_ms`）与 `(scope_kind, scope_id)` 唯一索引、租户索引；无 `ALTER TABLE`、不改既有消息/文件库。
- 账本读写走单写队列短事务与只读连接；保存校验不可变 scope/tenant/created_ms 与 revision 递增；内存/SQLite 合同补充账本保存/加载/不可变/版本冲突/非法窗口断言。

`crates/asend-core/src/app/hosting.rs`：

- `assignment_used_bytes` / `compute_assignment_used_bytes`：按租户隔离从权威 `hosted_objects` + `hosted_replicas` 重算已计入字节（Verified/Degraded 且有 `bytes_verified`），清理后按 Removed 归零；`sync_assignment_storage_ledger` 持久化账本，恢复流程扫描并修复陈旧账本。
- 容量准入改用账本 `used_bytes` 校验配额并返回真实剩余额度；健康投影 `used_bytes`/容量检查改用权威账本值；复制/导入成功后同步账本（含幂等早返回路径），清理后同步释放。
- `prepare_hosting_object_mode` 先校验既有操作对象再准入容量，避免配额已满时幂等重放被错误拒绝；幂等匹配按对象首次 `created_ms` 重建原保留期，消除宿主时钟漂移导致的 `OPERATION_CONFLICT`。
- `charge_hosting_bandwidth`：取件内容与摘要校验成功后，枚举当前有效、动作覆盖、租户/群/实例代次匹配的全部授权，逐个加载/创建带宽账本；固定 1s 窗口内累计 `used_bytes`，容量为 `bandwidth_limit_bps / 8`；任一授权超限即全部不扣减并返回 `HOSTING_BANDWIDTH_LIMIT_EXCEEDED`；窗口过期重置、墙钟回拨 fail-closed `HOSTING_BANDWIDTH_WINDOW_INVALID`；全部校验通过后才依次落盘。

`crates/asend-cli/src/hosting_cli.rs`：

- `hosting-status` 的 item 行输出真实 `quota_bytes=` 与 `used_bytes=`，供运营/验证观察持久化账本。

`crates/asend-core/tests/architecture.rs`：

- 守卫补充资源账本领域类型/端口/表/窗口常量/应用方法与错误码，确认 kernel 仍无基础设施依赖、adapter 无 `ALTER TABLE`。

## 3. 验证结果

- `cargo fmt --all -- --check`：退出 **0**。
- `cargo test -p asend-kernel --locked --offline`：退出 **0**，**4 passed**（`evidence/HOST-12/reg-kernel.log`）。
- `cargo test -p asend-store-sqlite --test hosting_contract --locked --offline`：退出 **0**，**3 passed**（`evidence/HOST-12/reg-store-contract.log`）。
- `cargo test -p asend-core --test hosting_resource_ledger --locked --offline`：退出 **0**，**2 passed**（`evidence/HOST-12/core-resource-ledger.log`）：
  - 存储账本：40 字节导入与重放后 `used_bytes=40`、配额 64 下 `worst_case=25` 拒绝 `HOSTING_QUOTA_EXCEEDED`/`24` 准入、加入 20 字节后账本 60、陈旧账本经 `recover_hosting_state` 修复为 60、撤销并清理后账本与健康投影归零；时钟回拨 500ms 下导入重放仍幂等；
  - 带宽账本：设备 160bps/群 80bps/许可 80bps 交集上限 10 字节/秒，8 字节对象首次取件成功并在三条授权账本各计 8；同窗口二次取件 `HOSTING_BANDWIDTH_LIMIT_EXCEEDED` 且账本不变；重新打开 SQLite 适配器后同窗口仍拒绝；推进 1s 窗口后重置成功；再回拨时钟返回 `HOSTING_BANDWIDTH_WINDOW_INVALID` 且账本不变；无 `SAVED` 事件。
- `cargo test -p asend-core --locked --offline`：退出 **0**（`evidence/HOST-12/reg-core.log`），包含既有 `hosting_content`/`hosting_capacity_health`/`hosting_revocation`/`hosting_migration`/`hosting_acceptance`/`hosting_handover_faults`/`hosting_platform*` 回归。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**25 passed**（`evidence/HOST-12/architecture.log`）。
- `cargo test -p asend-desktop --test hosting_wizard --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-12/desktop-hosting-wizard.log`；真实桌面 HTTP 导入后 `GET /api/v1/hosting` 显示 `used_bytes=19`）。
- `cargo test -p asend-cli --test hosting_cli --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-12/cli-hosting.log`；真实 CLI 导入后 status 显示 `used_bytes=16`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-12/ci-check.log`，`evidence/HOST-12/ci-check.exit`）；**100 个测试结果合计 358 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-12/openspec.log`）。
- `git diff --check`：退出 **0**。

## 4. ND 状态更新

- ND42：由 `NOT_RUN` 更新为 **PASS（本地持久化资源账本/限速模型）**——设备/群/许可配额与有效授权交集带宽账本落盘、超限拒绝不自动扩容、重启保持、窗口重置、时钟回拨拒绝、存储配额扣减/重放/恢复/清理释放。真实网络限速传输、多节点/多租户共享账本、万人容量与附件25 实机演练仍 `NOT_RUN`。
- ND39/ND45/ND46/ND47 与附件25 实机故障/容量演练保持 `NOT_RUN`（见 `evidence/HOST-10.md`/`HOST-11.md`）。

## 5. 未测项（NOT_RUN）

- 真实网络传输中的字节限速/背压/慢端与多节点分发，实际网络吞吐/带宽测量；
- 多节点/多租户共享资源账本、跨节点账本汇总、真实平台租户容量；
- 真实双机、真实断电/满盘/ENOSPC/EIO/弱网/Windows/macOS/移动/Tauri/独立实现、附件25 实机故障与万人容量演练；
- ND39 外部存储适配器决策、ND45 跨机源离线取件与真实 SAVED 屏障、ND46/47 files101 完整场景；
- 远程平台控制面仍 `DRAFT_NOT_FROZEN`/`NOT_RUN`。

## 6. 回退方式

删除：

- `crates/asend-core/tests/hosting_resource_ledger.rs`
- `evidence/HOST-12/`、`evidence/HOST-12.md`

还原：

- `crates/asend-kernel/src/{hosting.rs,config.rs}` 资源账本类型/ID/端口/窗口常量
- `crates/asend-store-sqlite/src/hosting_manager.rs` `hosting_resource_ledger` 表与端口实现、合同测试
- `crates/asend-core/src/app/hosting.rs` 资源账本同步/带宽扣减/幂等与健康/清理接入、`architecture.rs` 守卫
- `crates/asend-cli/src/hosting_cli.rs` item `quota_bytes`/`used_bytes` 输出与测试断言
- `openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录

无既有 `messages.db`/`files.sqlite` schema 迁移；`hosting.sqlite` 仍为未发布 v1，新增账本表后旧本地 v1 库会在打开时按缺失表 fail-closed 拒绝（不覆盖/不回滚）；不触碰既有证据/`evidence/UI-GUIDE-01/`。

## 7. 下一步

继续按顺序推进本地可验证残余缺口：ND39 外部存储不支持严格撤销的适配器决策；ND45/46/47 files101 完整场景及真实双机/故障/容量演练待环境具备后执行并评审 3.1。不自动提交、不推送。
