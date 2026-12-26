# HOST-10 端到端/故障/容量证据收口

2026-12-26，任务 **HOST-10**（按 `openspec/changes/m1-hosting-grant/implementation-plan.md` 顺序；承接 HOST-09）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 core generation 修复、验收用例、真实双 serve + Chrome 复验与证据收口；未提交、未推送。

## 1. 目标与边界

收口托管能力的本地端到端/故障/容量证据，并对 ND06/07/08/12/13/14/39/42/45/46/47 与附件25 逐项给出 `PASS`/`FAIL`/`NOT_RUN`，明确区分：

- 真实本机/受控数据目录/受控 SQLite/真实 CLI 多进程/真实双 serve + Chrome 验证；
- 注入存储探针/测试双桩（不冒充真实满盘/断电/跨机）；
- 尚未具备环境的能力（真实双机、真实断电、满盘、弱网、Windows/macOS/移动/Tauri/独立实现、万人容量演练）统一 `NOT_RUN`。

## 2. 红灯与修复（ND08 实例代次）

新增 `crates/asend-core/tests/hosting_acceptance.rs`（4 项：ND06/ND07/ND08/ND13）。首跑 **3 passed / 1 failed，退出 101**（`evidence/HOST-10/red-acceptance.log`）：

- ND08 失败：节点 `instance_generation` 从 1 更新为 2（模拟重启后新实例）后，旧 assignment 的写入仍成功，健康投影仍把 device/group 委派显示为可用；缺少对当前节点实例代次的重核。

修复 `crates/asend-core/src/app/hosting.rs`：

- `hosting_grant_check` 新增当前节点 `instance_generation` 校验；旧代次 grant 不再被视为健康，返回 `HOSTING_GENERATION_STALE`。
- `ensure_assignment_grants_current` 加载节点当前代次并核对三层 grant 链，代次不匹配返回冲突 `HOSTING_GENERATION_STALE`。
- `hosting_retrieval_check` 透传 `HOSTING_GENERATION_STALE`，旧实例取件路径不健康。
- `acquire_hosting_lease` 获取租约前重核 grant 链，避免旧实例继续取得租约。
- `crates/asend-core/tests/architecture.rs` 增加 `HOSTING_GENERATION_STALE` 守卫。

修复后 `hosting_acceptance` **4 passed**（`evidence/HOST-10/core-acceptance.log`）：

- ND06：设备允许与群委派动作无交集返回 `HOSTING_SCOPE_EMPTY`；缺失群委派返回 `HOSTING_GRANT_NOT_FOUND`；无分配/租约产生。
- ND07：群委派存在而设备撤销后，新许可 `HOSTING_GRANT_REVOKED`，原分配 `REVOKED`、租约冻结、写入 `HOSTING_ASSIGNMENT_REVOKED`，不自动换源。
- ND08：旧实例代次下写入/旧许可/健康检查均返回/显示 `HOSTING_GENERATION_STALE` 且整体不可用；按节点新代次重新签发设备/群许可与许可成功。
- ND13：激活未证明旧主隔离 `HOSTING_TAKEOVER_BLOCKED` 且不切换；隔离激活+对账+恢复后旧租约写入 `HOSTING_LEASE_CONFLICT`，新租约可写，旧代次无泄漏。

## 3. ND 验收矩阵（逐项）

| 编号 | 条件/期望 | 判定 | 证据与范围说明 |
|---|---|---|---|
| ND06 | 设备允许、群未委派 → 拒绝托管 | **PASS（本地模型）** | `hosting_acceptance::nd06_*`、`hosting_grants`；真实 SQLite/AppService，无分配/租约；未涉及真实跨机平台。 |
| ND07 | 群委派而设备撤销 → 停止新增资源使用 | **PASS（本地模型）** | `hosting_acceptance::nd07_*`、`hosting_revocation`；停新许可/新写入、分配撤销、冻结租约、不换源。 |
| ND08 | 重启后旧实例宣告健康 → 重新验证前不可用（实例代次） | **PASS（本地持久化模型）** | `hosting_acceptance::nd08_*`（修复后）、`hosting_capacity_health`；节点代次更新后旧写入/旧许可/健康均 `HOSTING_GENERATION_STALE`，新代次重新授权；真实 OS 重启/跨进程旧实例宣告未执行。 |
| ND12 | 冻结后目标校验失败 → 未激活且可证明时才解冻 | **NOT_RUN** | 本地已有冻结/暂存/隔离激活拒绝测试（`hosting_migration`、`hosting_acceptance::nd13_*`），但没有失败后显式解冻 API 与跨节点目标校验，无法满足完整条件。 |
| ND13 | 切换后旧主重启 → 旧代次写入被拒绝 | **PASS（本地模型）** | `hosting_acceptance::nd13_*`、`hosting_migration`；切换/对账/恢复后旧租约 `HOSTING_LEASE_CONFLICT`、旧代次无写入；真实旧主独立进程重启与旧快照回切未执行。 |
| ND14 | 切换登记响应丢失 → 状态未知禁止双边解冻，权威查询 | **NOT_RUN** | 本地崩溃后部分激活恢复有覆盖（`hosting_migration`），但没有网络响应丢失/双边解冻协议/远程权威查询与结果未知编排。 |
| ND39 | 外部存储不支持严格撤销 → 不选入严格候选，适配器决策 | **NOT_RUN** | 当前仅本地 `FileHostingContentStore`；无外部存储适配器候选模型与严格撤销决策流程；本地清理仍诚实标注 `CONTROLLED_STORAGE_ERASURE_NOT_EXECUTED`。 |
| ND42 | 设备授权有限流量 → 按上限受控分发不自动扩容，资源账本 | **NOT_RUN** | 已有设备/群配额字段、`F ≥ R+B+H` 准入与 `used_bytes` 校验（`hosting_capacity_health`），但未实现真实带宽限速分发与完整持久化资源账本扣减/回收；不记通过。 |
| ND45 | 会后第三天发布并关机，授权异地会员可从托管源申请，源端关闭及保存证明 | **NOT_RUN** | 仅本地同进程源文件删除后托管取件与 `member_saved=false`/`FILE_COMMIT_BARRIER_REQUIRED`（`hosting_content`）；真实跨机源离线取件、真实文件提交 SAVED 屏障与关机后异地申请未实现/未执行。 |
| ND46 | 下载完成未同意共享 → 零对外供源，上传日志 | **NOT_RUN** | 本地向导只导入显式选择单文件且需确认（`v07_live_hosting`、`hosting_wizard`），可作为边界证据；但 files101 下载未同意共享的完整外部供源/上传日志场景未执行。 |
| ND47 | 成员协传中途停用 → 新许可失效且本地个人原件保留，停发与文件记录 | **NOT_RUN** | 本地撤销停止新许可/新提交（`hosting_revocation`/`hosting_acceptance::nd07_*`）且清理不声称删除本地副本；但成员协传（files101）中途停用完整流程与文件记录未执行。 |

## 4. 附件25 节点失效与大群容量演练矩阵

按附件25要求，真实故障/容量演练全部 **NOT_RUN**（不以本地模型/测试双桩冒充）：

| 附件25 项目 | 判定 | 本地支撑/未测说明 |
|---|---|---|
| 单机托管关机 → 新审批暂停，私聊继续 | **NOT_RUN** | 真实关机/断电未执行；CLI 多进程持久化与分配恢复测试仅本地模型。 |
| 两台主备互相失联 → 备用不自行变可写 | **NOT_RUN** | 无真实双机/网络分区；本地单写租约/冻结/未隔离接管拒绝已测（`hosting_migration`）。 |
| 三投票节点领导者掉电 → 多数接管、群主不变 | **NOT_RUN** | 治理副本/多节点共识未实现，无真实三节点环境。 |
| 三节点分区 1:2 → 少数侧拒绝写入 多数侧受理 | **NOT_RUN** | 同上。 |
| 三节点只剩一台 → 停止新治理/审批/敏感授权 | **NOT_RUN** | 同上。 |
| 恢复前旧领导者回归 → 同步并重新核权，不重放旧操作 | **NOT_RUN** | 本地旧代次写入拒绝与恢复修复已测（`hosting_migration`、`hosting_acceptance::nd13_*`）；无真实领导者/任期。 |
| 恢复旧备份 → 已删除会员/过期授权不复活 | **NOT_RUN** | 备份/恢复与可信水位流程未实现。 |
| 治理正常但唯一文件源中断 → 不显示文件健康、不生成虚假保存 | **NOT_RUN（真实场景）** | 本地来源不可达/缺失健康原因码、不伪造健康和 `member_saved=false` 屏障有覆盖（`hosting_content`/`v07_live_hosting`），但不是多节点治理+真实文件源故障演练。 |
| 已发放许可后撤回 → 停新许可/无新应用层提交，在途与历史分账 | **NOT_RUN（附件25 实测）** | 本地模型 PASS 支撑：撤销级联/冻租约/停写/清理诚实义务（`hosting_revocation`、`hosting_acceptance::nd07_*`）；真实在途字节分账与真实跨机撤销传播未执行。 |
| 5000 人 10 秒申请 200 MB / 10000 人各取 500 MB / 频道扇出 / 单慢端 / 单节点掉线 / 多分发节点份额 | **NOT_RUN** | 无真实万人群/多分发节点/慢端/弱网/容量阈值基线；本轮仅本地单机容量公式/配额注入测试，不产生容量验收结论。 |

附件25 要求的构建号、物理故障域、身份、磁盘持久化、租约、策略代次、网络基线、真实恢复时间（RTO）、损失集合等完整台账均未采集，保持 `NOT_RUN`。

## 5. 本地端到端/真实进程与浏览器证据

- **真实双 serve + Chrome**：`node crates/asend-desktop/tests/v07_live_hosting.mjs`（`V07_OUT_DIR=evidence/HOST-10/live`）退出 **0**，**25/25 passed**（`evidence/HOST-10/live-hosting.log`）：
  - 双 `asend-desktop serve` 进程 + 真实 Chrome 1440×900；
  - 真实群消息送达/群会话可见；
  - 群管理“群组托管”真实入口/向导读取真实投影；
  - 预览显示配额/保留期/范围/风险且无写入；
  - 故意缺源返回真实 `HOSTING_SOURCE_UNAVAILABLE`、步骤未显示成功、真实配置记录已落库但无对象；
  - 写入文件后真实重试发布 `PUBLISHED`；API `replica_verification=healthy` 而 `available=false`、`reachability/trust=unknown`，页面显示“未完全通过”；
  - 真实撤销群委派级联运行许可/分配并显示 `complete=false`/`user_local_copies_removed=false` 与未验证本地副本义务；
  - 截图：`evidence/HOST-10/live/hosting-{options,preview,error-retry,complete-checks,revoked}-1440.png`。
  - 说明：这是同机回环双进程 + 本机 WSL/Windows Chrome，不是真实双机/公网/跨机平台验证。
- **真实 CLI 多进程持久化**：
  - `crates/asend-cli/tests/hosting_cli.rs` 退出 0（独立进程 setup→replay→status→events→revoke→status→cleanup→bad flag）；
  - `hosting_platform_cli.rs`、`hosting_platform_ops_cli.rs` 退出 0（平台显式 opt-in、隔离、访问审计、只读导出 SQLite 字节不变）。
- **受控容量/故障注入（非真实满盘/断电）**：
  - `hosting_capacity_health` 4 passed：`F ≥ R+B+H` 溢出/配额，ENOSPC/只读/权限/探测不可用，Linux 系统探测自由空间与只读目录；
  - 以上仅覆盖本地公式与受控探针/目录，真实满盘、真实只读介质、EIO/断盘、断电恢复仍 `NOT_RUN`。

## 6. 验证命令与结果

- `cargo fmt --all -- --check`：退出 **0**。
- `cargo test -p asend-core --test hosting_acceptance --locked --offline`：退出 **0**，**4 passed**（`evidence/HOST-10/core-acceptance.log`）；红灯见 `red-acceptance.log`。
- 回归：
  - core：`hosting_grants` 1、`hosting_migration` 2、`hosting_capacity_health` 4、`hosting_revocation` 4、`hosting_content` 5、`hosting_platform` 3、`hosting_platform_ops` 2，全部 passed；
  - store：`hosting_contract` 3 passed；
  - desktop：`hosting_platform` 1、`hosting_health` 1、`hosting_wizard` 1、`hosting_grants` 1，全部 passed；
  - CLI：`hosting_cli` 1、`hosting_platform_cli` 1、`hosting_platform_ops_cli` 1，全部 passed；
  - `architecture` **25 passed**。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**。
- `./scripts/ci-check.sh`：退出 **0**；**98 个测试结果合计 353 passed、0 failed**；`openspec validate --all --strict` **127 passed**。
- 前端行为：`v04_info.mjs` 退出 **0**（41 checks ok）；`frontend_contract.mjs` 退出 **0**。
- `git diff --check`：退出 **0**。
- **环境波动记录（保留原始失败分母）**：并行定向运行中一次 `hosting_cli` 失败，stderr `INVALID_HOSTING_REQUEST: updated_ms before created_ms`（真实宿主墙上时钟在一次 CLI 子进程间回拨导致 fail-closed，原始日志 `evidence/HOST-10/cli-hosting-clock-rollback-failure.log`）；同命令重跑 passed，随后全量 CI passed。未将确定性时钟回拨注入/真实时钟回拨演练记为通过，仍为 `NOT_RUN`。

## 7. 未测项（NOT_RUN）

- 真实双机、真实公网/远程平台控制面（契约仍 `DRAFT_NOT_FROZEN`）、真实独立平台进程/多租户部署、独立实现与安全评审。
- 真实断电/强制杀进程写中断/真实满盘/只读介质/EIO/断盘/恢复旧备份/恢复后重新核权。
- 真实弱网、高并发/万人群容量、多分发节点、单慢端、真实跨机撤销传播与真实在途字节分账。
- ND12 显式失败后解冻/跨节点迁移、ND14 响应丢失双边状态未知/权威查询、ND39 外部存储适配器决策、ND42 真实带宽限速与资源账本、ND45 跨机源离线取件与真实 SAVED 屏障、ND46/47 files101 完整场景。
- Windows/macOS/移动真机、Tauri/WebView、时钟回拨/休眠唤醒；本轮真实 Chrome 仅 Linux/WSL + 现有 Chrome 环境。
- 真实平台运营 CLIs 之外的平台 UI、远程审计导出汇与独立审批/接管路径。

## 8. 回退方式

删除：

- `crates/asend-core/tests/hosting_acceptance.rs`
- `evidence/HOST-10/`、`evidence/HOST-10.md`

还原：

- `crates/asend-core/src/app/hosting.rs` 的节点 `instance_generation` grant 校验、健康 stale 原因与租约获取重核
- `crates/asend-core/tests/architecture.rs` `HOSTING_GENERATION_STALE` 守卫
- `openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录

无既有 `messages.db`/`files.sqlite` schema 迁移，不触碰既有证据/`evidence/UI-GUIDE-01/`。

## 9. 下一步

本地实施与证据收口完成；下一步在具备真实双机/故障/容量环境后执行附件25与 ND12/14/39/42/45/46/47 实机演练并评审 3.1。当前不自动提交、不推送。
