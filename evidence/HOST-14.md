# HOST-14 files101 本地取件保存与成员协传停用模型（ND45/ND46/ND47 本地模型）

2026-12-26，任务 **HOST-14**（HOST-13 后的本地补齐卡；补齐 ND45/ND46/ND47 的文件提交保存与成员供源默认关闭/停用本地模型）。基线 `ca4f7b8`；分支 `main`；保留原有未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮有 kernel / store-sqlite / core / ADR 改动与测试；未提交、未推送。

## 1. 目标与边界

按 D01、D02 P06～P09、D04-45、D05-54 与 cases101 ND45/ND46/ND47 补齐本地模型：

1. **ND45 本地保存证明**：源文件删除/适配器重开后，活跃群成员仍能从托管字节取件；新增本地保存流程把已验证的托管字节送入既有文件传输暂存、逐块/整文件摘要复核、原子发布与 `files.sqlite` `SAVED` 记录；只有真实 `SAVED` 证据落盘后才返回 `member_saved=true`/`saved_evidence=true`，原 `retrieve_hosting_object` 仍只返回 `member_saved=false`/`FILE_COMMIT_BARRIER_REQUIRED`。
2. **ND46 默认零对外供源**：下载/本地保存只产生 `direction=incoming` 文件记录；`RuntimeConfig::default().contribute_uploads=false`；未显式同意时启用成员供源返回 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED` 且不创建贡献记录/上传事件；没有隐式 upload/share 任务。
3. **ND47 成员协传停用**：显式 `device_owner_consent` + assignment `contribute` 动作 + 有效授权链 + 已发布对象 + 期限/带宽上限才可创建持久化成员贡献记录；成员本人按 revision 记录上传字节，停止后新上传请求 `HOSTING_CONTRIBUTION_STOPPED`，上传字节与事件保留；停止不删除、不修改成员本地个人原件。
4. **边界**：不修改原生 r2 协议；真实跨机/异地网络取件、真实关机三天、真实成员协传网络分片/多源/带宽调度、跨实现 SAVED 与附件25 故障/容量演练仍 `NOT_RUN`。

## 2. 红灯与实现

### 红灯

- 新增 `crates/asend-core/tests/hosting_files101.rs` 3 项（ND45 源离线成员本地保存/真实 SAVED/重放幂等/原 retrieve 不声称 SAVED；ND46 下载不自动开启供源/无同意拒绝/无贡献记录或上传日志；ND47 贡献启用/上传/非本人拒绝/停用后拒绝新上传/本地原件保留/事件保留）。
- 实现前退出 **101**（缺 `HostingContribution*` 类型/`HostingLocalSaveRequest`/`save_hosting_object_local`/`enable_hosting_contribution`/`record_hosting_contribution_upload`/`stop_hosting_contribution`/`save_local_object` 与仓库贡献端口，`evidence/HOST-14/red-files101.log`）。
- 实现后定向测试一次通过；无产品测试跳过或伪造。

### 实现

`crates/asend-kernel/src/{hosting.rs,files.rs}`：

- 新增 `HostingContributionState::{Active,Stopped,Expired}`、`HostingContribution` 领域校验（对象/分配/群/节点/成员/租户/带宽/期限/revision）与 `HostingRepository` 的 `save_contribution`/`load_contribution`/`list_contributions` 端口。
- 新增事件类型 `ContributionUpdated` 与目标类型 `Contribution`，结果码由应用层固定写入 `CONTRIBUTION_ENABLED`/`CONTRIBUTION_UPLOADED`/`CONTRIBUTION_STOPPED`。
- `TransferOperations` 新增 `save_local_object`（仅在适配器内执行真实文件提交序列，不新开网络会话）。

`crates/asend-store-sqlite/src/{hosting_manager.rs,tests/hosting_contract.rs}`：

- 未发布 `hosting.sqlite` v1 新增 `hosting_contributions` 表与 `(tenant_id, object_id)` 索引；保存校验不可变范围/对象关联/租户/revision/操作幂等，列表按租户/对象过滤；合同 Mem/SQLite 同步实现并补充贡献保存/重放/停用/revision 断言；schema 校验测试增加表检查。无 `ALTER TABLE`，不改 `messages.db`/`files.sqlite` schema。

`crates/asend-store-sqlite/src/file_manager.rs` 与 `tests/ports_contract.rs`：

- `FileManager::save_local_object` 按真实提交屏障顺序执行：`create_offer → accept_on → open_data → write_block（逐块 blake3 校验与 fsync）→ data_end（Check/Ready 与整文件摘要复核）→ commit_prepare_at → publish_rename_at（原子改名 output）→ commit_finish_at（持久化 SAVED 与事件）`；仅接受单文件顶层对象，支持可选会话关联，不覆盖既有目标。
- `TransferOperations for FileManager` 委托该方法；`MemFileManager` 合同实现同样校验摘要/字节大小并进入 `Saved`，`ports_contract` 补充 local save 合同断言。

`crates/asend-core/src/app/{hosting.rs,mod.rs}`：

- 新增 `HostingLocalSaveRequest/Outcome` 与 `#[cfg(feature="transfer")] save_hosting_object_local`：校验 caller/operation/安全文件名；校验成员/会话/对象/租户；复用 `retrieve_hosting_object` 完成授权/期限/内容摘要/资源与带宽账本校验；按确定性 transfer_id 重放已保存记录（不重复写文件、不重复扣取件带宽），不完整记录显式 `HOSTING_LOCAL_SAVE_CONFLICT`；新保存计算原生 transfer manifest/final digest 并调用 `TransferOperations::save_local_object`，只在 SAVED 落盘后返回 `state="SAVED"`/`member_saved=true`/`saved_evidence=true`/`saved_barrier="FILE_COMMIT_BARRIER_COMPLETED"`。
- 新增 `HostingContributionEnableRequest/UploadRequest/StopRequest` 与 `enable_hosting_contribution`/`record_hosting_contribution_upload`/`stop_hosting_contribution`：显式同意、`contribute` 动作范围、有效授权链、Published/未过期对象、带宽上限不超过有效授权交集、保留期上限；上传仅贡献成员本人、校验状态/到期/assignment/授权链/对象并记录上传统计与事件，同操作重放幂等；停止按 revision 置 `STOPPED`、重放幂等、停用后上传明确拒绝；不删除本地原件。
- `app/mod.rs` 导出新请求/结果类型；`UnavailableHostingRepository` 补齐端口实现。

`docs/adr/ADR-009-hosting-files101-local-model.md`：

- 记录 ND45 真实文件提交屏障本地模型、ND46 默认关闭/显式同意与零对外供源、ND47 贡献记录/停用/原件保留，以及未测边界与回退。

`crates/asend-core/tests/architecture.rs`：

- 守卫补充贡献类型/表/端口、本地保存/贡献方法/错误码/事件、文件管理器提交屏障方法与 ADR-009 关键边界。

## 3. 验证结果

- `cargo fmt --all -- --check`：退出 **0**（`evidence/HOST-14/fmt.log`）。
- `cargo test -p asend-core --test hosting_files101 --locked --offline`：退出 **0**，**3 passed**（`evidence/HOST-14/core-files101.log`）：
  - ND45：源文件删除并重开托管仓库后，普通成员保存得到 `state=SAVED`、`member_saved=true`、`saved_evidence=true`、原生摘要与 manifest 正确，文件根 `output/handoff.bin` 字节一致；`files.sqlite` 传输记录 `SAVED`/`saved_evidence`/`incoming`；同操作重放不新增 SAVED 事件/不重复传输；原 `retrieve_hosting_object` 仍 `member_saved=false`/`FILE_COMMIT_BARRIER_REQUIRED`；
  - ND46：默认 `contribute_uploads=false`；下载/本地保存只产生 incoming 记录；无同意启用返回 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED` 且无贡献记录；无贡献记录上传返回 `HOSTING_CONTRIBUTION_NOT_FOUND`；无 `CONTRIBUTION_*` 事件、无 outgoing 文件事件；
  - ND47：启用贡献成功且重放幂等；本人上传 100 字节并重放幂等；非本人上传 `HOSTING_CONTRIBUTION_NOT_OWNER`；按 revision 停止后重放幂等，停用后新上传 `HOSTING_CONTRIBUTION_STOPPED` 且上传字节/revision/状态不变；本地个人原件字节保留；`CONTRIBUTION_ENABLED/UPLOADED/STOPPED` 事件存在。
- `cargo test -p asend-store-sqlite --test hosting_contract --test ports_contract --locked --offline`：退出 **0**，hosting contract **3 passed**、ports contract **3 passed**（`evidence/HOST-14/store-contract.log`，含 Mem/SQLite 贡献与 local save 合同）。
- `cargo test -p asend-kernel --locked --offline`：退出 **0**（`evidence/HOST-14/kernel.log`）。
- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**27 passed**（`evidence/HOST-14/core-architecture.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 **0**（`evidence/HOST-14/clippy.log`）。
- `./scripts/ci-check.sh`：退出 **0**（`evidence/HOST-14/ci-check.log`，`evidence/HOST-14/ci-check.exit`）；**103 个测试结果合计 368 passed、0 failed**；`openspec validate --all --strict` **127 passed**（`evidence/HOST-14/openspec.log`）。
- `git diff --check`：退出 **0**（`evidence/HOST-14/diff-check.log`）。

## 4. ND 状态更新

- ND45：由 `NOT_RUN` 更新为 **PASS（本地文件提交屏障模型）**——源文件删除/仓库重开后成员取回托管字节并经真实文件暂存/摘要/原子发布/`files.sqlite` SAVED 记录保存；真实跨机/异地网络取件、真实关机三天、跨实现 SAVED 仍 `NOT_RUN`。
- ND46：由 `NOT_RUN` 更新为 **PASS（本地默认关闭/零对外供源模型）**——下载不自动开启供源，未同意拒绝，无贡献记录/上传事件，文件记录仅 incoming；真实上传/外部共享网络与日志演练仍 `NOT_RUN`。
- ND47：由 `NOT_RUN` 更新为 **PASS（本地成员贡献启停模型）**——启用需显式同意与对象/动作/期限/带宽条件，本人上传计数，停用后新上传拒绝、上传记录/事件保留且本地个人原件不变；真实成员协传网络分发/分片/多源与租约停发演练仍 `NOT_RUN`。
- ND39/ND42 保持本地模型 PASS（`evidence/HOST-13.md`/`HOST-12.md`）；附件25 实机故障/容量演练保持 `NOT_RUN`。

## 5. 未测项（NOT_RUN）

- 真实跨机/异地网络取件、真实关机后三天再取件、跨实现/真实网络 SAVED；
- 真实成员协传网络分发、分片、多源、真实带宽调度与中途停发全链路；
- 真实外部对象存储/CDN 与跨地域撤销传播（ND39 实机）；
- 真实双机、断电/满盘/ENOSPC/EIO/弱网/Windows/macOS/移动/Tauri/独立实现、附件25 实机故障与万人容量演练；
- 远程平台控制面仍 `DRAFT_NOT_FROZEN`/`NOT_RUN`。

## 6. 回退方式

删除：

- `crates/asend-core/tests/hosting_files101.rs`
- `docs/adr/ADR-009-hosting-files101-local-model.md`
- `evidence/HOST-14/`、`evidence/HOST-14.md`

还原：

- `crates/asend-kernel/src/{hosting.rs,files.rs}` 的 `HostingContribution*`/事件枚举/端口与 `TransferOperations::save_local_object`
- `crates/asend-store-sqlite/src/hosting_manager.rs` `hosting_contributions` 表/实现与合同测试
- `crates/asend-store-sqlite/src/file_manager.rs` `save_local_object` 与 `ports_contract.rs` 合同
- `crates/asend-core/src/app/{hosting.rs,mod.rs}` 本地保存/贡献方法/类型/导出
- `crates/asend-core/tests/architecture.rs` 守卫
- `openspec/changes/m1-hosting-grant/{tasks.md,implementation-plan.md}` 与 `WORK.md` 本轮记录

不改既有 `messages.db`/`files.sqlite` schema（仅使用既有 `transfers`/`file_events` 表记录 SAVED），`hosting.sqlite` 仍为未发布 v1（新增 `hosting_contributions` 表后旧本地 v1 缺表时 fail-closed 不覆盖）；不触碰既有证据/`evidence/UI-GUIDE-01/`。

## 7. 下一步

本地可验证残余缺口继续按优先级评估（如 files101 体验/运营可视化或跨机复用边界）；真实双机/故障/容量/外部存储/远程平台控制面与附件25/3.1 评审待环境与契约具备后执行。不自动提交、不推送。
