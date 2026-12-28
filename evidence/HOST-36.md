# HOST-36 跨机托管 ND 验收阻塞隔离、契约缺口台账与 Windows 原生托管 CLI 全流程

2026-12-27，任务 **HOST-36**（按优先级第 4 项评估并推进 `m1-hosting-grant` 的 HOSTING ND 真实跨机验收：先按规范冲突处理记录/隔离受阻跨机分支，再完成不依赖未冻结跨机契约的真实 Windows 原生 PE 托管 CLI 全流程）。基于当前工作树（含 HOST-19～HOST-35 未提交改动；Windows `asend-cli.exe` 为 HOST-33 包 SHA-256 `317e377c2975d8f03f9c91f58bd8fe50871b891e4090faa717bdfeb9d870a56d`）；未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 规范冲突与受阻分支隔离（AGENTS 要求）

- 输入 A（验收要求）：`openspec/changes/m1-hosting-grant/tasks.md` 2.4/3.1 要求收集 ND06/07/08/12/13/14/39/42/45/46/47 真实证据并通过双机/故障/容量评审；`reference/v0.10.1/contracts/cases101.csv` 定义各场景期望。
- 输入 B（契约边界）：`reference/v0.10.1/docs/asend_D02_原生通信协议规范_V0.10.1.md` P41/P43/P46 明确 X101 为宿主行为模型、无分配帧编号/线上字段/ALPN，不能编码进旧版 r2 会话，需单独启用匹配的实验实现；`AGENTS.md` 规定原生 asend/1 修订 1.1-r2 尚未冻结、X96～X101 候选禁止直接发布为线上兼容能力；`docs/adr/ADR-007-hosting-remote-control.md` 与 `docs/contracts/hosting-platform-remote-control-contract.md` 规定远程适配器前必须独立冻结契约，当前状态 `DRAFT_NOT_FROZEN`，不得改 r2 帧/ALPN/Envelope 或复用 loopback token。
- 两个期望冲突：
  1. 期望产出真实跨机 HOSTING ND 通过证据；
  2. 现有冻结能力只有 transport-neutral 本地 `AppService`/`hosting.sqlite` 与本地 CLI/受控桌面 HTTP，**没有**跨机托管控制/内容分发/成员协传网络契约与实现；私自经 r2/Envelope/X101 或公网 HTTP 实现会违反上述边界。
- 隔离决定：不实现未冻结跨机 wire、不伪造跨机通过；将真实跨机托管 ND06/07/08/12/13/14/39/42/45/46/47 与附件25 实机项保持 **BLOCKED/NOT_RUN**；`tasks.md` 2.2/2.3/2.4/3.1 不勾选；继续不受影响的工作（本卡完成 Windows 原生 PE 托管本地全流程证据）。
- 契约缺口记录：已在 `docs/contracts/hosting-platform-remote-control-contract.md` 追加第 10 节（状态仍 `DRAFT_NOT_FROZEN`），明确平台远程控制草案**不**覆盖会员端跨机取件/协传网络通道、外部存储严格撤销传播（ND39）、真实限速分发（ND42），需另行立项评审冻结；未冻结前禁止借用本草案或 r2 自由字段实现。

## 2. ND 本地证据就绪台账（不重写历史，HOST-10 之后状态以本表为准）

| 编号 | 本地/受控证据现状（已执行） | 真实跨机/故障证据 |
|---|---|---|
| ND06 | PASS（本地模型，HOST-10 `hosting_acceptance::nd06_*`，无交集/缺群委派拒绝且无分配租约） | NOT_RUN/BLOCKED |
| ND07 | PASS（本地模型，HOST-10 `nd07_*`，撤销设备/停新许可/冻结租约） | NOT_RUN/BLOCKED |
| ND08 | PASS（本地持久化模型，HOST-10 `nd08_*`，旧实例代次 `HOSTING_GENERATION_STALE`） | NOT_RUN/BLOCKED（真实旧进程/重启未测） |
| ND12 | PASS（本地持久化模型，HOST-11 `hosting_handover_faults`，显式解冻/目标未激活回退/冲突拒绝） | NOT_RUN/BLOCKED（真实目标校验/跨节点响应丢失） |
| ND13 | PASS（本地模型，HOST-10 `nd13_*` 与 HOST-11） | NOT_RUN/BLOCKED（真实旧主独立进程重启） |
| ND14 | PASS（本地持久化模型，HOST-11 部分激活/状态未知恢复/禁止双边解冻） | NOT_RUN/BLOCKED（远程权威查询/真实响应丢失） |
| ND39 | PASS（本地适配器决策，HOST-13 严格撤销能力声明/不合格不选入） | NOT_RUN/BLOCKED（真实外部存储/CDN/跨地域） |
| ND42 | PASS（本地资源账本/带宽窗口模型，HOST-12） | NOT_RUN/BLOCKED（真实网络限速分发/多节点） |
| ND45 | PASS（本地模型/CLI/UI/Windows 真实内核，HOST-14/15/16/30/36：源删除后本地保存提交屏障 SAVED/摘要一致） | NOT_RUN/BLOCKED（真实跨机托管源与授权异地会员） |
| ND46 | PASS（本地模型/CLI/UI/Windows 真实内核，HOST-14/15/16/36：未同意拒绝且无上传记录） | NOT_RUN/BLOCKED（真实跨机零对外供源/上传审计） |
| ND47 | PASS（本地模型/CLI/UI/Windows 真实内核，HOST-14/15/16/18/19/30/36：上传→停用→新上传拒绝且本地文件保留） | NOT_RUN/BLOCKED（真实跨机成员协传网络） |

- 附件25 全部真实故障/容量/万人/多节点/恢复演练仍 `NOT_RUN/BLOCKED`，不得由本地模型或本次 Windows 主机结果外推。
- 历史 `evidence/HOST-10.md` 矩阵保留原样作为当时快照；本表汇总 HOST-11～HOST-36 后续就绪状态，不构成真实跨机通过结论。

## 3. 真实 Windows 内核 PE 托管 CLI 全流程（不受跨机契约阻塞）

- 环境：当前 Windows 主机（WSL interop 运行原生 PE32+ `target/native-win-release/release/asend-cli.exe`，与笔记本 HOST-33 包同 SHA-256 `317e377c...870a56d`）；`cmd.exe /c ver` 记录 `Microsoft Windows [版本 10.0.26300.10251]`（`evidence/HOST-36/windows-version.log`）；全新数据目录 `E:\projects\asend\target\win-accept-36`。
- 说明：这是真实 Windows NT 内核/文件系统/路径/SQLite/CLI 流程，不是 Linux；但运行在当前 Windows 主机而非 192.168.124.18 笔记本，也不是跨机/断电，边界如实标注。
- 步骤与结果（每步原始输出/退出码见 `evidence/HOST-36/*.log` 与 `summary.log`）：
  1. `group-save` 退出 0（`group saved epoch=1 members=1`）。
  2. `hosting-setup --file source.bin --allow-contribute true` 退出 0，`state=PUBLISHED`；相同 operation_id 重放退出 0 返回相同 ids（幂等）。
  3. `hosting-status`：assignment `ACTIVE`，`used_bytes=40`，`replica_verification=healthy(HOSTING_REPLICAS_VERIFIED)`，`reachability=unknown`/`trust=unknown`/`retrieval_path=unavailable(HOSTING_SOURCE_UNREACHABLE)`（未伪造健康）；`hosting-events` 退出 0。
  4. 删除源文件后 `hosting-download --file-name saved-win36.bin` 退出 0：`state=SAVED member_saved=true saved_evidence=true saved_barrier=FILE_COMMIT_BARRIER_COMPLETED delivered_bytes=40`；重放同 operation_id 返回同 `transfer_id=9d6d94ee...`；落盘 `files/output/saved-win36.bin` 经 Windows `certutil -hashfile ... SHA256` 与源一致 `76e666f4e2e661599414649d42d81d833163fc5dfa68a55461c45389351fa897`（`certutil-saved-win36.log`）。
  5. `hosting-contribute-enable --consent false` 退出 1 `HOSTING_CONTRIBUTION_CONSENT_REQUIRED`（无同意不创建协传）；`--consent true`（到期不超过对象保留期）退出 0 `state=ACTIVE ... revision=1`；`hosting-contribute-upload --bytes 100` 退出 0 `uploaded_bytes=100 revision=2`，同操作重放保持 `uploaded_bytes=100 revision=2`。
  6. `hosting-contribute-stop --expected-revision 2` 退出 0 `state=STOPPED uploaded_bytes=100 revision=3`；停用后新上传退出 1 `HOSTING_CONTRIBUTION_STOPPED`；个人原件 `original.bin` 与已保存副本哈希不变（`3e101e8a...4bd` / `76e666f4...897`，`certutil-original.log`）。
  7. `hosting-revoke --grant-id <group_grant> --expected-revision 1` 退出 0 `state=revoked revision=2`；`hosting-cleanup` 退出 0 `objects_stopped=1 replicas_marked_removed=1 controlled_replicas_erased=1 complete=false user_local_copies_removed=false obligations=USER_LOCAL_COPIES_NOT_VERIFIED`；清理前 `hosting-objects` 文件数 1、清理后 0（受控副本实际擦除）；`hosting-status` 显示 `available=false state=degraded reason_code=HOSTING_ASSIGNMENT_REVOKED`、group_delegation `HOSTING_GRANT_REVOKED`、object `REVOKED`、contribution 保留 `STOPPED uploaded_bytes=100 revision=3`；`hosting-events` 保留脱敏事件。
- 结论：Windows 原生 PE 下本地自托管配置/导入/幂等/取件保存屏障/摘要核对/协传启停/撤销级联/受控内容擦除/诚实义务工作正常，支撑 ND45/46/47 本地与平台维度；不改变真实跨机 NOT_RUN/BLOCKED 结论。

## 4. 本地验证

- 文档/契约改动不改产品代码/schema/协议；运行 `cargo test -p asend-core --test architecture --locked --offline`、`openspec validate --all --strict`、`git diff --check`（结果见 `evidence/HOST-36/checks.log`）。
- 不重跑全量 ci-check：HOST-33 后无 Rust 源码改动（仅文档/证据/WORK 与测试产物）；若要求可在后续提交前统一执行。

## 5. 未测项（NOT_RUN）

- 真实跨机托管控制/内容取件/成员协传契约与实现、平台远程控制面（`DRAFT_NOT_FROZEN`）、外部对象存储/CDN、真实限速分发、跨机权限撤销传播。
- 真实断电/强制杀进程写中断/满盘/EIO/时钟回拨/睡眠唤醒、附件25 故障与万人容量演练、笔记本实机托管本地流程（本卡仅在当前 Windows 主机经 WSL interop 执行）、macOS/移动/Tauri/独立实现。
- 未冻结跨机契约前，不将本卡或任何本地/Windows 主机结果记为真实双机 HOSTING 验收通过。

## 6. 回退方式

- 删除 `evidence/HOST-36.md`、`evidence/HOST-36/`、`target/win-accept-36/` 与 `WORK.md` 对应记录；
- 删除 `docs/contracts/hosting-platform-remote-control-contract.md` 第 10 节（恢复原 `DRAFT_NOT_FROZEN` 草案文本）；
- 不涉及产品源码/schema/协议改动；不删除历史证据或 `evidence/UI-GUIDE-01/`。
