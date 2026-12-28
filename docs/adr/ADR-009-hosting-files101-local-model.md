# ADR-009 files101 托管取件保存与成员协传停用本地模型

- 日期：2026-12-26
- 状态：已采纳（HOST-14 / ND45、ND46、ND47 本地模型边界；真实网络/跨机/容量演练 NOT_RUN）
- 范围：会后离线托管取件到真实本机文件提交屏障、下载不自动开启成员供源、成员协传启停与本地原件保留；对应 D01、D02 P06～P09、D04-45、D05-54 与 `cases101.csv` ND45/ND46/ND47
- 关联：`ADR-006-hosting-grant-boundaries.md`、`ADR-008-hosting-storage-adapter-decision.md`、`openspec/changes/m1-hosting-grant/implementation-plan.md`

## 问题

ND45/ND46/ND47 不是仅靠“取件返回字节”或“撤销后不写”就能闭环：

- **ND45**：会后第三天发布并关机，授权异地会员应从托管源申请；源端关闭后仍需可读，并且拿到的本地文件必须通过真实文件提交屏障（暂存、摘要复核、发布/重命名、SAVED 记录），不能把托管取件或下载完成直接当作 `SAVED`。
- **ND46**：会员下载完成不等于同意对外供源；成员供种/协传默认关闭，未获设备所有者同意、群策略和对象授权时不得创建上传/贡献记录，也不得产生对外上传日志。
- **ND47**：成员协传中途停用时，新许可/新上传必须立即失效，已上传字节和停用记录要保留，且不得删除成员本地个人原件或已保存副本。

当前托管 `retrieve_hosting_object` 只返回 `member_saved=false` 与 `FILE_COMMIT_BARRIER_REQUIRED`，尚未把取回字节送入实际文件提交屏障；成员协传也尚无领域记录与停用语义。

## 决定

1. **ND45 本地保存经由真实文件提交屏障**
   - 新增 `HostingLocalSaveRequest` 与 `save_hosting_object_local`（仅启用文件传输适配器时可用）：先调用 `retrieve_hosting_object` 完成活跃成员/租约后授权链/未过期/已发布/副本摘要/资源账本与带宽账本校验，再将被验证的托管字节交给 `TransferOperations::save_local_object`。
   - `FileManager::save_local_object` 走既有 `create_offer → accept → open_data → write_block → data_end → commit_prepare → publish_rename → commit_finish` 路径：写入暂存区、逐块摘要、整文件复算、原子发布到文件根 `output/`、持久化 `SAVED` 与 `saved_evidence`；不新建网络传输会话，不修改原生 r2 帧/协议。
   - `HostingLocalSaveOutcome` 只有在真实 `files.sqlite` 记录进入 `SAVED` 且最终摘要一致后才返回 `state="SAVED"`、`member_saved=true`、`saved_evidence=true`、`saved_barrier="FILE_COMMIT_BARRIER_COMPLETED"`；原 `retrieve_hosting_object` 仍保持 `member_saved=false`/`FILE_COMMIT_BARRIER_REQUIRED`，二者不混淆。
   - 同一 `operation_id` 使用确定性 transfer_id；重放只在既有记录已 `SAVED`、字节数/摘要/主体/清单一致时返回原结果，不重复写文件、不新增 SAVED 事件、不重复扣减取件带宽；同一 operation_id 但清单、主体或会话不一致的既有记录显式 `HOSTING_LOCAL_SAVE_CONFLICT`，不覆盖目标文件；同一 operation_id 且清单一致但上次失败/未完成的记录允许经原文件暂存/摘要/重命名/SAVED 屏障重试，不把失败尝试当作 SAVED。
   - 这只是本地单机提交屏障模型；真实跨机/异地网络取件、真实关机时间和跨实现 SAVED 仍为 `NOT_RUN`。

2. **ND46 下载不自动开启成员供源**
   - 成员供源/协传默认关闭：`RuntimeConfig::default().contribute_uploads=false`；下载与本地保存只生成 `direction=incoming` 的文件记录，不自动创建贡献记录、对外供源任务或上传事件。
   - `enable_hosting_contribution` 必须显式收到 `device_owner_consent=true`；未同意返回 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED` 且不写入贡献记录；还必须同时满足：assignment 范围包含 `contribute` 动作、当前有效三层授权链、已发布未过期对象、显式正带宽上限（不超过有效授权交集）且到期不超过对象/分配保留期。
   - 拒绝/未启用状态不产生 `CONTRIBUTION_*` 审计事件或 `outgoing` 上传日志；不默认第三方上传、中继或公网入口。

3. **ND47 成员协传启停与个人原件保留**
   - 新增持久化 `HostingContribution`（独立 `hosting_contributions` 表于未发布 `hosting.sqlite` v1）记录对象/分配/群/节点、成员主体、租户、最大带宽、有效期、已上传字节、状态（`ACTIVE`/`STOPPED`/`EXPIRED`）、revision 与操作元数据；保存带不可变范围与 revision/幂等校验。
   - `record_hosting_contribution_upload` 只允许贡献成员本人在有效且未停用状态下记录上传字节；重放同操作幂等；无记录返回 `HOSTING_CONTRIBUTION_NOT_FOUND`，非本人 `HOSTING_CONTRIBUTION_NOT_OWNER`，停用后 `HOSTING_CONTRIBUTION_STOPPED`，过期 `HOSTING_CONTRIBUTION_EXPIRED`，并重新核对 assignment 状态/授权链与对象发布状态。
   - `stop_hosting_contribution` 由贡献成员按 `expected_revision` 立即把状态置为 `STOPPED` 并递增 revision，记录 `CONTRIBUTION_STOPPED` 脱敏事件；停用后新的上传/许可请求失败且不增加已上传字节；停用只停止服务与新增提交，不触碰、不删除成员本地个人原件或既有本地保存副本。
   - 新增 `HostingContributionEnabled`/`Uploaded`/`Stopped` 事件结果码（`HostingEventKind::ContributionUpdated`、`HostingTargetKind::Contribution`）；事件只含公开 ID/状态/结果码/revision/时间，不含文件名正文或路径。

4. **桌面真实投影与界面（HOST-16）**
   - `AppService::hosting_workspace` 在既有健康投影外返回仅含公开摘要的自托管对象与协传记录（不含正文、源路径、存储引用或操作 ID）；`GET /api/v1/hosting` 返回 `objects`/`contributions` 供真实 UI 渲染。
   - 桌面群组托管向导新增成员取件/本地保存与成员协传面板：仅对真实 `PUBLISHED` 对象显示保存入口；保存经真实路由返回后才显示 `state=SAVED`/`saved_evidence`/`delivered_bytes`；未勾选设备所有者同意时拒绝发起协传；已启用协传展示群组、对象、最大带宽、到期时间、已上传字节，支持按真实 revision 停用；下载/保存不会自动生成协传记录，停用不删除个人原件或已保存副本。

5. **协传到期与撤销/清理级联（HOST-18）**
   - `expire_hosting_records` 除既有 grant/assignment/object 过期外扫描 Active 协传：到期、所属 assignment 非 Active/保留期结束、或对象非 Published/保留期结束即标记为 `EXPIRED`（revision+1、记录 `CONTRIBUTION_EXPIRED` 事件），结果新增 `expired_contributions` 计数；重复扫描幂等不重复事件。保存上限与已上传字节保持真实。
   - 分配撤销（含 grant 级联）和清理对仍 Active 的协传执行同一失效收口，保留 `uploaded_bytes` 与审计事件；失效后新上传/停止请求返回 `HOSTING_CONTRIBUTION_EXPIRED`，不增加字节、不删除成员个人原件或已保存副本；清理物理擦除受控字节时仍保留协传记录。
   - 桌面协传面板对 `EXPIRED` 显示诚实失效提示并移除停用按钮，不将失效协传显示为可继续供源。

6. **本地保存失败后的可恢复重试（HOST-22）**
   - 目标文件已存在等真实文件提交屏障失败返回 `HOSTING_LOCAL_SAVE_FAILED`，保留原目标文件不变、不产生 `SAVED`/`saved_evidence`；同 operation_id 但不同文件名/清单返回 `HOSTING_LOCAL_SAVE_CONFLICT`。
   - 排除阻塞后，同一 operation_id 且清单/主体/会话一致的失败/未完成本地保存可重试，经 `retrieve_hosting_object` 重新校验托管字节后再次走真实暂存、摘要、发布重命名与 `SAVED` 落盘；成功后才返回 `SAVED`，不跳过提交屏障，不重复产生 SAVED 事件。

7. **协传有效期不超过有效授权交集（HOST-24）**
   - `enable_hosting_contribution` 同时计算有效 device_allow/group_delegation/runtime_permit 的最早到期时间 `effective_expiry`；请求到期超过对象保留期、分配保留期或 `effective_expiry` 任一者返回 `HOSTING_RETENTION_EXCEEDED` 且不创建记录/事件，不显示超出授权寿命的 `ACTIVE` 协传。
   - 恰好等于授权到期边界仍可启用；到达该边界后新上传按 HOST-18 失效收口为 `HOSTING_CONTRIBUTION_EXPIRED` 并保留已上传字节。

8. **内容降级即时失效成员协传（HOST-25）**
   - `degrade_hosted_content` 将对象/副本降级为 `Degraded` 后，立即通过 `expire_contributions_for_object` 把该对象上仍 `ACTIVE` 的成员协传持久化为 `EXPIRED`（revision+1、保留上传字节、写 `CONTRIBUTION_EXPIRED` 事件）。
   - 降级后 workspace/UI 不再显示 ACTIVE 供源，新上传按既有失效语义返回 `HOSTING_CONTRIBUTION_EXPIRED`；不等待下一次过期扫描。

9. **自托管 CLI 状态投影（HOST-29）**
   - `hosting-status` 从只读打开的自托管 workspace 输出公开对象/协传摘要（`objects=`/`contributions=` 计数与 `asend-hosting object`/`asend-hosting contribution` 行），字段仅公开 ID、状态、大小/保留期/带宽/到期/已上传字节/修订等，不包含正文、源路径、本地文件名、`storage_ref` 或操作 ID。
   - 与桌面 `/api/v1/hosting` 自托管投影及平台只读运营视图保持一致的可发现性；只读状态命令不写数据库。

10. **界面默认协传有效期不超过有效授权交集（HOST-30）**
   - `enableHostingContributionFromUi` 在有效期输入留空时不再直接使用对象 `retention_until_ms`，而是通过 `hostingDefaultContributionExpiry` 计算对象保留期与当前有效 device_allow/group_delegation/runtime_permit 最早到期的较小值；显式填写仍由后端按同一规则校验。
   - 修复 HOST-24 后真实 Chrome 回归暴露的“对象创建略晚导致 retention 超出授权到期”界面默认值拒绝问题；不改变后端校验。

## 影响

- 正面：ND45 的“托管取件 → 本机 SAVED”不再由调用方/UI 自行推断，而是真实经过现有文件提交屏障；ND46/ND47 从“默认不做”提升为可执行的 consent/动作范围/对象/期限校验及持久化启停记录，不伪造上传或删除原件。
- 成本：新增 `hosting_contributions` 表与端口/合同，以及文件传输端口 `save_local_object`；后续真实成员协传网络分发、跨机多源、真实带宽调度仍需独立实验/契约，不在本轮冒充完成。
- 兼容：不修改原生 r2 协议，不新增外部 crate，不改既有 `messages.db`/`files.sqlite` schema；`hosting.sqlite` 仍为未发布 v1，旧本地 v1 缺表时 fail-closed 拒绝且不覆盖。

## 验证结果

- HOST-14 先写失败测试：`asend-core/tests/hosting_files101.rs` 3 项（ND45 源文件删除后成员本地保存产生真实文件 SAVED 记录且重放幂等、原 retrieve 仍不声称 SAVED；ND46 下载不自动开启分享/无同意拒绝/无贡献记录与上传日志；ND47 启用/上传/停用后拒绝新上传、上传字节与事件保留、本地原件不变），实现前退出 **101**（见 `evidence/HOST-14/red-files101.log`）。
- 实现后定向测试、store 合同、kernel/architecture、clippy、`./scripts/ci-check.sh`、`openspec validate --all --strict`、`git diff --check` 结果见 `evidence/HOST-14.md`。
- 真实跨机/异地网络取件、真实关机三天、真实成员协传网络分片/多源、真实带宽调度、SAVED 跨实现与附件25 故障/容量演练均为 `NOT_RUN`。

## 可逆退出

删除 `docs/adr/ADR-009-hosting-files101-local-model.md`、`crates/asend-core/tests/hosting_files101.rs` 与 `evidence/HOST-14*`；移除 kernel `HostingContribution*`/事件枚举/端口、store `hosting_contributions` 表与实现/合同、`TransferOperations::save_local_object` 及适配器实现、core 本地保存与贡献方法/导出、architecture 守卫、任务/计划/WORK 记录。不更改既有数据库与 `evidence/UI-GUIDE-01/`；回退后可保留只读文件与托管审计，不删除用户已保存文件。
