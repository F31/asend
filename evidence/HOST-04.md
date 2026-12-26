# HOST-04 托管配额容量准入与诚实健康投影

2026-12-26，任务 **HOST-04**（按 `openspec/changes/m1-hosting-grant/implementation-plan.md` 顺序；承接 HOST-03）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 kernel/core/desktop 与测试/架构守卫改动；未提交、未推送。

## 1. 目标与边界

在 HOST-02 双层授权与 HOST-03 单写租约之上实现：

1. 配额/容量准入：纯领域 `F ≥ R + B + H` 校验（可用空间、其他任务未落盘预留、本次最坏新增、保留底线），以及分配配额 `used + B ≤ quota`；溢出按不足拒绝。
2. 显式失败：容量不足、配额不足、ENOSPC、只读、权限失败、探测不可用、节点不可用均明确错误，不假定成功。
3. 诚实健康投影：`hosting_health` 按 assignment 分项输出发现、可达、可信、设备允许、群委派、容量、副本校验、取件路径八项及原因码；无证据/未校验副本/来源不可达/只读/满盘/未配置均不显示健康或可用。
4. 动态 `GET /api/v1/hosting`：保留鉴权（无 token 401），返回真实投影、`promised_auto_takeover=false`、`missing` 原因码与 `items`，不再返回静态 `NOT_IMPLEMENTED`。

未实现 HOST-05+ 的撤销/过期/清理 API 与审计、内容复制/发布/取件、桌面/CLI 分配/租约/容量动作入口与 UI 向导、平台运营/租户真实部署/远程控制面。

## 2. 红灯（先写失败测试）

- 新增 `crates/asend-core/tests/hosting_capacity_health.rs`（4 项真实 DataDir/`hosting.sqlite`/`AppService`、可注入容量探针）。实现前运行 `cargo test -p asend-core --test hosting_capacity_health --locked --offline` 退出 **101**，缺 `HostingCapacityAdmissionRequest`/domain storage probe/health 类型，日志 `evidence/HOST-04/red-core-capacity-health.log`。
- 新增 `crates/asend-desktop/tests/hosting_health.rs`（真实 `serve`、GET 鉴权与动态投影）。实现前运行 `cargo test -p asend-desktop --test hosting_health --locked --offline` 退出 **101**，断言失败：旧静态投影 `reason_code=NOT_IMPLEMENTED` 而非 `HOSTING_NOT_CONFIGURED`，日志 `evidence/HOST-04/red-desktop-hosting-health.log`。

## 3. 实现内容

- **kernel 纯领域与端口**（`crates/asend-kernel/src/hosting.rs`、`config.rs`）：
  - `HostingCapacityBudget`、`HostingCapacityDenial::{StorageInsufficient,QuotaInsufficient}`、`check_hosting_capacity`：`checked_add` 计算 `R+B+H` 与 `used+B`，溢出或 `F < R+B+H` 返回 StorageInsufficient，`used+B > quota` 返回 QuotaInsufficient。
  - `HostingHealthState::{Healthy,Degraded,Unavailable,Unknown}`、`HostingProjectionState::{Available,Degraded,Unavailable}` 及字符串投影。
  - `HostingStorageSnapshot { free_bytes, read_only }`、`HostingStorageProbeError::{Full,ReadOnly,PermissionDenied,Unavailable}`、`HostingStorageProbe::probe(&Path)` 端口（kernel 仍无文件系统/网络/SQLite 访问）。
  - `HOSTING_NODE_FRESH_MS = 60_000`（仅作可达性证据新鲜度窗口）。
- **系统容量探测适配器**（`crates/asend-core/src/hosting_storage.rs`）：
  - `SystemHostingStorageProbe` 检查目录存在、目录权限只读；Linux 64 位使用 `statvfs` 读取 `f_bavail × f_frsize`；Windows 使用 `GetDiskFreeSpaceExW` FFI；其他平台 fail-closed 返回 Unavailable；无新外部依赖。
- **应用服务**（`crates/asend-core/src/app/{hosting.rs,mod.rs}`）：
  - `AppService` 注入 `Arc<dyn HostingStorageProbe>`（默认系统探测），新增 `with_hosting_storage_probe` 便于测试注入。
  - `HostingCapacityAdmissionRequest` / `HostingCapacityAdmission` 与 `admit_hosting_capacity`：校验 caller、活跃群成员、有效 assignment/当前 Held lease/generation、节点可用；探测只读拒绝 `HOSTING_STORAGE_READ_ONLY`，ENOSPC `HOSTING_STORAGE_ENOSPC`，权限 `HOSTING_STORAGE_PERMISSION_DENIED`，探测不可用 `HOSTING_STORAGE_UNAVAILABLE`；领域规则拒绝 `HOSTING_CAPACITY_INSUFFICIENT` / `HOSTING_QUOTA_EXCEEDED`；节点不可用 `HOSTING_NODE_UNAVAILABLE`。
  - `HostingHealthProjection` / `HostingAssignmentHealth` / `HostingHealthCheck` 与 `hosting_health`：
    - 八个独立检查：`discovery`、`reachability`、`trust`、`device_allow`、`group_delegation`、`capacity`、`replica_verification`、`retrieval_path`。
    - 节点未注册/撤销、绑定撤销、双许可缺失/撤销/过期/范围空、探测失败/只读/满盘/权限/空间不足、对象 Preparing/副本未校验/摘要大小不一致/数量不足、节点不可达等均给出独立原因码，且整体 `available=false`、不显示 `healthy`。
    - 空配置返回 `state=unavailable`、`reason_code=HOSTING_NOT_CONFIGURED`、八个检查均 unavailable、`items=[]`；仓储不可用返回 `HOSTING_STORAGE_UNAVAILABLE`。
    - 所有检查 healthy 才 `available=true`、`state=available`、`reason_code=HOSTING_READY`；顶层 `checks` 聚合最差状态、`missing` 汇总去重原因码；`promised_auto_takeover=false`。
- **桌面动态投影**（`crates/asend-desktop/src/{hosting_api.rs,routes.rs,projections.rs}`）：
  - 新增 `hosting_health_json` 将 core 投影序列化为严格 JSON（不输出内部路径/内容）；`GET /api/v1/hosting` 在 token 校验后调用 `state.app.hosting_health()`，失败返回统一 API 错误。
  - 移除静态 `hosting_json()`；`flows.hosting` 缺项更新为 `hosting_content_flow`/`desktop_hosting_ui`/`revocation_cleanup`/`dual_machine_platform`。
  - 前端未新增/改造 UI（HOST-07），既有通用投影面板继续读取 `state/reason_code/missing`，不显示虚假入口。
- **测试与架构守卫**：
  - `hosting_capacity_health.rs` 4 项：公式边界/溢出/配额；容量准入 ENOSPC/只读/权限/探测不可用/非成员/旧代次/节点不可用/租约过期；健康投影空态/八项/健康态/未校验副本/来源不可达/只读/满盘；Linux 真实系统探测自由空间与只读目录。
  - `desktop/tests/hosting_health.rs` 1 项：真实 serve 下未带 token 401、带 token 200 动态空配置投影、八项检查与 missing。
  - 更新 `desktop/tests/snapshot.rs` 对动态 `/api/v1/hosting` 的断言；`frontend_contract.mjs` mock 改为动态形状；`architecture.rs` 增加 HOST-04 能力与错误码/桌面调用守卫。

## 4. 验证结果

- `cargo fmt --all -- --check`：退出 **0**。
- `cargo test -p asend-core --test hosting_capacity_health --locked --offline`：退出 **0**，**4 passed**（`evidence/HOST-04/core-capacity-health.log`）。
- `cargo test -p asend-desktop --test hosting_health --locked --offline`：退出 **0**，**1 passed**（`evidence/HOST-04/desktop-hosting-health.log`）。
- HOST-02/HOST-03 回归：`hosting_grants` 1 passed、`hosting_migration` 2 passed（`evidence/HOST-04/core-grants-regression.log`、`core-migration-regression.log`）。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**24 passed**（`evidence/HOST-04/architecture.log`）。
- `cargo test -p asend-desktop --test snapshot --locked --offline`：退出 **0**，**9 passed**（`evidence/HOST-04/desktop-snapshot.log`）。
- `node --check crates/asend-desktop/tests/frontend_contract.mjs` 退出 **0**；`node crates/asend-desktop/tests/frontend_contract.mjs` 退出 **0**（`evidence/HOST-04/frontend-contract.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-04/clippy.log`）。
- `cargo check --workspace --all-targets --locked --offline`：退出 **0**（`evidence/HOST-04/cargo-check.log`）。
- `./scripts/ci-check.sh`：退出 **0**；**88 个测试结果合计 328 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-04/ci-check.log`、`ci-check.exit`）。
- `git diff --check`：退出 **0**。

## 5. 未测项（NOT_RUN）

- HOST-05+：撤销/过期/清理与审计、内容副本/发布/取件、桌面/CLI 分配/租约/容量动作入口与 UI 向导、平台租户运营/真实部署/远程控制面均未实现。
- `hosting_health` 为本地仓储/绑定/探针动态投影，尚无真实远端网络探测；真实节点可达性与服务信任需后续运行时/受控运营接入；来源不可达/未校验副本仅通过本地仓储记录与探针注入验证，未进行真实跨机取件。
- 容量准入的 `R` 由调用方显式传入，尚无持久化在途预留表；`B` 尚无内容传输/副本元数据自动估算，HOST-06 需接入真实预留账本。满盘/只读通过探针注入和 Linux 目录权限验证；未注入真实 ENOSPC 介质错误、EIO、非 root 权限或 Windows 磁盘满。
- Windows 容量探测 FFI 仅编译通过（由 ci 工作区检查覆盖），未在 Windows 运行；macOS、32 位平台及其他目标 fail-closed（返回 Unavailable）未运行。
- 真实双机、断电、弱网、Windows/macOS 真机、移动、Tauri/WebView、真实时钟回拨/休眠唤醒仍 `NOT_RUN`。

## 6. 回退方式

删除：
- `crates/asend-core/src/hosting_storage.rs`
- `crates/asend-core/tests/hosting_capacity_health.rs`
- `crates/asend-desktop/tests/hosting_health.rs`
- `evidence/HOST-04/`、`evidence/HOST-04.md`

还原：
- `crates/asend-kernel/src/{hosting.rs,config.rs}` HOST-04 新增类型/常量
- `crates/asend-core/src/{lib.rs,app/mod.rs,app/hosting.rs}` HOST-04 探针/准入/健康增补
- `crates/asend-desktop/src/{hosting_api.rs,routes.rs,projections.rs}` 动态投影与 flows 缺项
- `crates/asend-desktop/tests/{snapshot.rs,frontend_contract.mjs}` 断言/mock
- `crates/asend-core/tests/architecture.rs` 守卫
- `openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录

无既有 `messages.db`/`files.sqlite` schema 迁移；不触碰既有消息/文件库与 `evidence/UI-GUIDE-01/`。

## 7. 下一步

按计划执行 **HOST-05**：先写失败测试，实现撤销、过期、清理与脱敏审计：撤销立即停新许可/新提交，按状态暂停/取消而不是换源，不虚假声称完全删除本地副本，日志不记录密钥/正文/完整路径；不实现 HOST-06+ 内容托管/UI/平台运营。本轮单卡停止，不自动提交、不推送。
