# 群组托管与平台托管实施计划

- 日期：2026-12-26
- 状态：HOST-00～HOST-46 本地实施、真实双机传输/发现/群组/弱网验证、跨机契约提案、Phase 0 逻辑契约、Phase 1 纯 wire codec、Phase 2 持久 replay/schema v2、Phase 3 远程只读平台运营通道、Phase 4 会员跨机取件 ND45、Phase 5 成员协传控制/限速 ND42/46/47、Phase 6 外部存储准入评审门禁 ND39 与 Phase 7 平台控制独立审批模型/拒绝审计边界完成；HOST-47 重建 Windows x64 包并完成 Windows 原生本机回环冒烟；HOST-48 补齐会员取件持久 replay/审计与重复带宽扣减避免；HOST-49 交付 SSH 驱动双机自动化验收脚本（dry-run/脚本测试/PowerShell encoded command smoke 通过，真实 SSH 运行待笔记本上线/OpenSSH 配置）；真实双机 LAN HOST-42/43/44（笔记本 192.168.124.18 无响应）、真实远程写/接管/租约回收、外部存储真实撤销传播、真实跨机托管 HOSTING ND、故障/容量与 3.1 验收仍 BLOCKED/NOT_RUN
- 依据：`docs/adr/ADR-006-hosting-grant-boundaries.md`、`docs/adr/ADR-007-hosting-remote-control.md`、`design-review.md`、D02 P41/P43/P46、D05-51～54、附件24第2阶段
- 执行纪律：每卡先写失败测试、单卡停止并报告、更新 `WORK.md` 与独立 `evidence/`；未执行/环境不足写 `NOT_RUN`；不修改 `reference/`；不自动提交/推送；不改既有 `messages.db`/`files.sqlite` schema。

## 1. 目标与边界

建设可选、可撤销、证据诚实的群组托管能力，自托管与平台托管共用同一授权/租约/资源/内容模型：

- 设备所有者允许服务 + 群管理侧委派取交集后才可签发运行许可；
- 单写者由持久化租约/revision/代次约束，无旧主隔离证据禁止强制接管；
- 撤销立即停新许可与新增提交，按顺序暂停/取消/清理，不虚假声称删除用户本地副本；
- 能力/健康/容量/副本校验/取件路径分开显示，无证据不显示健康/离线可用/已保存；
- 平台运营方是独立服务主体，按租户隔离、opt-in、默认关闭、不持群主凭据、不绕过 grant；
- 本阶段不做外置协调集群/MQ/缓存、不新增外部 crate、不修改原生 r2 协议或把 X101 当生产能力；
- 多节点 Raft/治理副本、频道分发、完整内容组件、容量演练留给后续变更。

前置门禁：`m1-node-runtime` 2.4b/3.1 仍 NOT_RUN；只推进不依赖真实环境的本地实现，真实双机/断电/Windows/独立实现等保持 NOT_RUN。

## 2. 架构原则

- **单一职责/高内聚**：kernel 只放纯领域与端口；store-sqlite 唯一持 schema/事务/队列；core `AppService` 只编排；desktop/CLI 只解析鉴权/适配展示。
- **低耦合/依赖倒置**：`AppService` 注入 `HostingRepository`/现有群/文件/绑定/操作端口；不直接访问 rusqlite、网络或 UI。
- **轻量化**：独立 `hosting.sqlite` schema v1，不修改既有库表；不引外部服务或新依赖。
- **组件化/可扩展**：`provider_kind`（self/platform）、`tenant_id`、`service_subject`、`instance_generation` 作为领域字段，不复制两套逻辑。
- **可视化/诚实**：`GET /api/v1/hosting`/`recovery` 动态投影检查项与原因码；禁用时保持明确未开放。
- **安全/可靠/可维护**：严格 JSON、令牌+Origin+写权限、幂等操作、secret-free 日志、损坏/只读拒绝、租约代次、失败测试和架构守卫。

## 3. 模块与数据

| 位置 | 内容 |
|---|---|
| `crates/asend-kernel/src/hosting.rs` | 领域类型/状态/校验/端口 trait |
| `crates/asend-store-sqlite/src/hosting_manager.rs` | `hosting.sqlite` schema v1、有界单写队列、端口实现 |
| `crates/asend-core/src/app/hosting.rs` | 授权交集、运行许可、分配/租约、配额/健康、撤销/清理、内容托管编排 |
| `crates/asend-desktop/src/hosting_api.rs` | 严格 HTTP、鉴权、动态投影、操作映射 |
| `assets/{app.js,index.html,style.css}` | 群管理托管向导、我的设备允许服务、状态/撤销/缺失条件 |
| `crates/asend-cli` | 受权运营命令（节点/租约/撤销/清理/审计） |

建议逻辑表：`hosting_nodes`、`hosting_grants`（device_allow/group_delegation/runtime_permit）、`hosting_assignments`、`hosting_leases`、`hosted_objects`、`hosted_replicas`、`hosting_events`；具体列由 HOST-01 合同测试冻结。租户/服务主体/代次贯穿所有记录与查询。

## 4. 任务卡与顺序

| 卡 | 目标 | 关键红灯/验收 | 状态 |
|---|---|---|---|
| HOST-00 | 门禁/边界/权限模型/远程控制 ADR | ADR-006/007、本计划、证据与 WORK | 已完成 |
| HOST-01 | kernel 领域 + `hosting.sqlite` 端口/适配器 | 内存/SQLite 同合同；schema/损坏/只读/冲突/幂等 | 已完成（`evidence/HOST-01.md`） |
| HOST-02 | 双层授权与运行许可 | 缺任一层/交集空/过期/撤销/旧 revision/旧 generation/错群/错租户/非授权群操作者全拒绝 | 已完成（`evidence/HOST-02.md`） |
| HOST-03 | 分配、租约与单写迁移 | 并发写/旧 generation/无租约/未隔离强制接管/冻结期写入全拒绝；崩溃重启 | 已完成（`evidence/HOST-03.md`） |
| HOST-04 | 配额容量与健康投影 | `F ≥ R+B+H`；ENOSPC/只读/来源不可达/未校验副本不显示健康；动态 `/hosting` | 已完成（`evidence/HOST-04.md`） |
| HOST-05 | 撤销、过期、清理与审计 | 停新许可/新提交；暂停取消不换源；不虚假完全删除；日志脱敏 | 已完成（`evidence/HOST-05.md`） |
| HOST-06 | 最小托管内容副本/发布/取件 | PREPARING→HOSTED→PUBLISHED；源离线取件；摘要/过期撤销拒绝；SAVED 独立屏障 | 已完成（`evidence/HOST-06.md`） |
| HOST-07 | 自托管 CLI/桌面 UI 向导 | 真实服务+Chrome；选项/预览/确认/撤销/错误/重试；无假入口 | 已完成（`evidence/HOST-07.md`） |
| HOST-08 | 平台服务主体/租户隔离 | 默认关闭、opt-in、跨租户拒绝、服务主体不持群主凭据、审计/清理隔离 | 已完成（`evidence/HOST-08.md`） |
| HOST-09 | 平台运营工具 + 远程控制契约 | CLI/审计；远程 wire 未冻结前保持 NOT_RUN，不塞入 r2 帧/loopback token | 已完成（`evidence/HOST-09.md`，远程 wire 仍 NOT_RUN） |
| HOST-10 | 端到端/故障/容量证据收口 | 真实双进程/可用双机/重启/满盘/撤销/浏览器；ND/附件25 逐项 PASS/FAIL/NOT_RUN | 已完成本地证据收口（`evidence/HOST-10.md`；真实双机/满盘/断电/ND12/14/39/42/45/46/47 与附件25 实机演练 NOT_RUN） |
| HOST-11 | 交接失败显式解冻/状态未知恢复 | 补齐 ND12/ND14 本地语义；目标未激活才可解冻/取消、已激活禁止双边解冻/回切、恢复权威查询 | 已完成本地模型（`evidence/HOST-11.md`；真实网络响应丢失/跨机迁移仍 NOT_RUN） |
| HOST-12 | 资源账本与带宽上限（ND42 本地模型） | 持久化存储 `used_bytes` 账本/配额扣减回收/恢复修复；有效授权交集带宽 1s 窗口账本、超限拒绝不扩容、重启保持、时钟回拨拒绝 | 已完成本地模型（`evidence/HOST-12.md`；真实网络限速分发/多节点/容量演练仍 NOT_RUN） |
| HOST-13 | 存储适配器严格撤销决策（ND39 本地决策） | 适配器能力声明、逐项硬条件拒绝、外部不支持严格撤销不选入候选、无自动降级/扩容、本地存储准入与 core 读写前复核 | 已完成本地决策（`evidence/HOST-13.md`；真实外部存储/CDN/跨地域撤销传播仍 NOT_RUN） |
| HOST-14 | files101 本地取件保存与成员协传停用（ND45/46/47 本地模型） | 源离线本地保存走真实文件提交屏障并落盘 SAVED/幂等；下载不自动开启供源/无同意拒绝；贡献启用/上传/停用与新上传失效、原件保留 | 已完成本地模型（`evidence/HOST-14.md`；真实跨机/异地/成员协传网络/跨实现 SAVED 仍 NOT_RUN） |
| HOST-15 | files101 本地操作入口（CLI/受控 HTTP） | CLI 下载保存/贡献启停命令与显式 `--allow-contribute`；桌面严格鉴权 4 路由、解析器、AppService 适配与真实测试 | 已完成本地入口（`evidence/HOST-15.md`；未扩展 UI，真实跨机/外部/容量仍 NOT_RUN） |
| HOST-16 | files101 桌面投影与真实界面 | 自托管 workspace 仅公开对象/协传摘要；向导新增仅 `PUBLISHED` 保存、显式同意才启用协传、展示真实字段并停用；真实 Chrome 验证 23/23 | 已完成本地界面（`evidence/HOST-16.md`；真实跨机/外部/容量仍 NOT_RUN） |
| HOST-17 | 托管清理受控内容擦除（ADR-010） | `erase_object` 删除本地受控 `hosting-objects` 字节；失败/不合格存储保留诚实义务并可重试；保留用户源/SAVED 副本与 `complete=false` | 已完成本地清理（`evidence/HOST-17.md`；真实断电/满盘/EIO/外部存储仍 NOT_RUN） |
| HOST-18 | 成员协传到期与撤销/清理级联 | 到期扫描/分配撤销/清理把 Active 协传持久化 EXPIRED 并保留上传字节/事件；失效后上传/停止拒绝；UI 显示 EXPIRED 且无停用按钮 | 已完成本地生命周期（`evidence/HOST-18.md`；真实跨机/外部/容量仍 NOT_RUN） |
| HOST-19 | 撤销/失效分配下的 files101 对象入口收口 | 仅 ACTIVE 分配下 PUBLISHED 对象显示保存/协传按钮；撤销/过期/未激活对象显示关闭原因无按钮；真实 Chrome 回归通过 | 已完成本地 UI 收口（`evidence/HOST-19.md`；真实跨机/外部/容量仍 NOT_RUN） |
| HOST-20 | 平台运营公开对象/协传摘要与服务主体 files101 边界 | 平台只读快照/导出含租户内公开对象/协传摘要且不含正文/路径/storage_ref；workspace 与平台视图隔离；服务主体 files101 动作全拒绝 | 已完成本地边界（`evidence/HOST-20.md`；远程控制面仍 DRAFT_NOT_FROZEN，真实跨机/外部/容量 NOT_RUN） |
| HOST-21 | 撤销级联崩溃后重试收敛（2.3 恢复/撤权边界） | 已持久化 Revoked 的授权/分配在新 operation id 重试时仍收敛子许可/分配/租约/协传；不重复写状态/事件 | 已完成本地持久化模拟（`evidence/HOST-21.md`；真实 kill -9/断电/ENOSPC/EIO 与跨机/外部/容量 NOT_RUN） |
| HOST-22 | 成员本地保存失败后的诚实状态与同操作重试恢复（2.3 失败/恢复边界） | 真实 TargetExists 失败不产生 SAVED/不覆盖原文件；同 operation id 清单不一致拒绝；排除阻塞后同操作经真实 retrieve+文件提交屏障重试落盘 SAVED | 已完成本地真实文件屏障失败/重试（`evidence/HOST-22.md`；ENOSPC/EIO/断电与跨机/外部/容量 NOT_RUN） |
| HOST-23 | 托管内容读取 IO 失败降级与真实恢复（2.3 假健康/读取失败边界） | 真实读取 IO 错误持久化对象/副本 Degraded、健康不再 Healthy、返回诚实错误；真实 copy+publish 后恢复 Published 且取件/健康恢复 | 已完成本地目录占位 IO 模型（`evidence/HOST-23.md`；真实 ACL/ENOSPC/EIO/断电与跨机/外部/容量 NOT_RUN） |
| HOST-24 | 成员协传有效期不得超过有效授权交集（2.3 授权期限/状态诚实边界） | 协传到期超过对象/分配保留期或有效授权最早到期即拒绝且不建记录/事件；边界值可启用，到达边界上传诚实 EXPIRED 并保留字节 | 已完成本地逻辑时钟模型（`evidence/HOST-24.md`；真实跨机/外部/容量 NOT_RUN） |
| HOST-25 | 托管内容降级时即时失效成员协传（2.3 状态/失效边界） | 内容降级为 Degraded 后该对象 Active 协传即时 EXPIRED、保留上传字节与事件；workspace/UI 不显示假 ACTIVE，之后上传返回 CONTRIBUTION_EXPIRED | 已完成本地目录占位 IO 降级模型（`evidence/HOST-25.md`；真实 ACL/ENOSPC/EIO/断电与跨机/外部/容量 NOT_RUN） |
| HOST-26 | 过期租约持久化冻结与时钟回拨防静默复活（2.3 时钟恢复/租约边界） | 到期 Held 租约在过期扫描或写入/续期/冻结观测时持久化 Frozen/revision+1/EXPIRED 事件；时钟回拨不复活写权限；可经显式 stage/activate(old_writer_isolated)/reconcile 恢复 | 已完成本地逻辑时钟模型（`evidence/HOST-26.md`；真实时钟回拨/断电与跨机/外部/容量 NOT_RUN） |
| HOST-27 | 过期租约显式 Expired 状态与禁止回拨解冻复活（2.3 收口） | 过期持久化 `Expired`；写入/续期/冻结/解冻均拒绝且回拨不影响；恢复仅经显式迁移/旧主隔离/对账；不回拨静默复活旧写者 | 已完成本地逻辑时钟模型（`evidence/HOST-27.md`；真实时钟回拨/断电与跨机/外部/容量 NOT_RUN） |
| HOST-28 | 平台远程控制写/租约回收/强制接管本地显式拒绝与审计（2.3/平台边界收口） | 平台服务主体请求三类控制动作统一 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN` 并写拒绝审计事件，不改状态；未授权/错租户/禁用不写事件 | 已完成本地拒绝与审计边界（`evidence/HOST-28.md`；远程 wire/独立审批远程契约仍 DRAFT_NOT_FROZEN，真实远程平台/跨机/外部/容量 NOT_RUN） |
| HOST-29 | 自托管 CLI `hosting-status` 公开对象/协传投影（2.3/可发现性收口） | 只读 workspace 输出 objects/contributions 计数与公开摘要行，展示真实 PUBLISHED/STOPPED/上传字节等，不含正文/路径/本地文件名/storage_ref/操作ID | 已完成本地只读投影（`evidence/HOST-29.md`；真实跨机/外部/容量 NOT_RUN） |
| HOST-30 | 界面默认协传有效期不超过有效授权交集（真实 Chrome 回归发现 HOST-24 联动缺陷） | 留空默认取对象保留期与有效授权最早到期较小值，修复 UI 默认值被后端诚实拒绝；真实 Chrome V09 14/14、V08 23/23、V07 25/25 | 已完成真实 Chrome 本地回环回归（`evidence/HOST-30.md`；真实双机/断电/容量 NOT_RUN） |

每卡结束必须：`cargo fmt --all -- --check`、相关 `cargo test`/`clippy -D warnings`/`node --check`、必要的真实 Chrome/服务验证、`openspec validate --all --strict`、`git diff --check`；更新 `WORK.md` 与独立证据目录。

## 5. 验收映射

- 授权/租户/版本：ND06、ND07、ND08、ND12、ND13、ND14、ND39、ND42、ND45、ND46、ND47（按 `cases101.csv` 条件逐项记录）。
- 故障/恢复/容量：附件25按构建/平台/配置单列；无真实环境证据写 `NOT_RUN`，保留失败/超时原始分母。
- 默认关闭与回退：关闭托管/平台入口后保存查询、审计、未完成任务状态；旧版本无法理解 `hosting.sqlite` 时只读导出，不回滚数据库。

## 6. 当前 NOT_RUN 门禁

- `m1-node-runtime` 2.4b（ND01/ND02/ND41、真实双机/断电/Windows/独立实现全套回归）与 3.1 联合验收；
- `m1-hosting-grant` 2.2/2.3/2.4/3.1；
- `m1-desktop-v0102-loop` D3.8 HOSTING/RECOVERY 动作；
- 远程平台控制面契约/真实跨机平台节点/公网入口/独立实现/容量演练；
- 已记录的真实 Tauri/WebView、移动真机、macOS、真实断电/弱网等平台项。

## 7. 首条 HOST-01 执行指令

```text
阅读 AGENTS.md、asend_OpenCode开发指南.md、WORK.md、docs/adr/ADR-006-hosting-grant-boundaries.md、ADR-007-hosting-remote-control.md、openspec/changes/m1-hosting-grant/{design-review,design,implementation-plan}.md 与 D02 P41/P43。

只执行 HOST-01：先写会失败的 kernel hosting 领域/端口与 SQLite 合同测试，再实现最小领域模型、HostingRepository 端口与独立 hosting.sqlite schema v1 适配器；不得改既有 messages.db/files.sqlite schema，不得新增外部依赖/网络/UI。完成后跑测试、clippy、openspec validate、git diff --check，新增 evidence/HOST-01/ 与 evidence/HOST-01.md，更新 WORK.md 并停止报告。
```

## 8. 后续部署验证与契约提案记录（HOST-31～HOST-59）

| 卡 | 范围 | 状态/证据 |
|---|---|---|
| HOST-31 | Windows x64 Plan B 包与真实双机配对/消息/文件 | 已完成（`evidence/HOST-31.md`；真实双机） |
| HOST-32 | CLI `resume-file-send`、接收端首帧 Offer/Resume/Status 与 120s 等待、真实双机 512MiB 断点续传 | 已完成（`evidence/HOST-32.md`；真实双机） |
| HOST-33 | 配对 Pending 过期后 trusted 统计诚实性（live_len）与 Windows 重打包；全量 ci-check 394 passed | 已完成（`evidence/HOST-33.md`） |
| HOST-34 | 真实双机 UDP 发现、发现式文件传输与 `send-group` 群组消息 | 已完成（`evidence/HOST-34.md`；真实双机） |
| HOST-35 | 真实双机 Linux 出向 netem 弱网/丢包/超时边界与弱网中断续传 | 已完成（`evidence/HOST-35.md`；真实双机单侧出向） |
| HOST-36 | 跨机 HOSTING ND 规范冲突隔离、本地就绪台账与当前 Windows 主机原生 PE 托管 CLI 全流程 | 已完成（`evidence/HOST-36.md`；非跨机托管） |
| HOST-37 | 跨机托管契约冻结提案 ADR-011（PROPOSED_NOT_FROZEN）与架构守卫 | 已完成提案（`evidence/HOST-37.md`；未评审冻结、不实施） |
| HOST-38 | 跨机托管契约评审记录、修订与 HOST-39～HOST-46 阶段拆卡 | 已完成仓库内 AI 角色评审（`evidence/HOST-38.md`；仅 Phase 0 HOST-39 获准准备实施，整体未冻结） |
| HOST-39 | Phase 0 transport-neutral 逻辑契约模型与纯校验（无网络/wire/schema/UI） | 已完成 Phase 0（`evidence/HOST-39.md`；HOST-40+ 与真实跨机仍 NOT_RUN） |
| HOST-40 | 独立 wire 契约草案（PROPOSED_NOT_FROZEN）与 Phase 1 纯 codec/固定向量/负向拒绝 | 已完成纯 codec（`evidence/HOST-40.md`；仅纯编解码范围评审，传输/replay/schema/真实跨机仍 NOT_RUN） |
| HOST-41 | 持久 replay/幂等请求记录与 `hosting.sqlite` 显式 v1→v2 迁移 | 已完成 Phase 2 存储/迁移（`evidence/HOST-41.md`；无远程入口，HOST-42+ 与真实跨机仍 NOT_RUN） |
| HOST-42 | 远程只读平台运营通道（mTLS/专用 ALPN `asend-hosting/1`/默认关闭/公开 payload/replay） | 已完成本地回环真实 mTLS/CLI 通道（`evidence/HOST-42.md`；真实双机 LAN/外部安全审计/HOST-43+ 仍 NOT_RUN） |
| HOST-43 | 会员跨机取件 ND45 内容流与本地真实 SAVED 提交屏障 | 已完成本地回环真实 mTLS/CLI 取件+本地 SAVED（`evidence/HOST-43.md`；真实双机 LAN/流式续传/HOST-44+ 仍 NOT_RUN） |
| HOST-44 | 成员协传网络 ND46/47 控制/字节计数与真实带宽窗口限速 ND42 | 已完成本地回环真实 mTLS/CLI 控制/计数与窗口限速（`evidence/HOST-44.md`；实际贡献字节内容流/去重存储/真实双机仍 NOT_RUN） |
| HOST-45 | 外部对象存储/CDN 适配器准入评审门禁 ND39 | 已完成本地默认关闭+依赖/许可证/平台/体积评审门禁与严格撤销写入/读取前拒绝（`evidence/HOST-45.md`；真实外部存储/CDN/撤销传播/缓存/地域与双机证据仍 NOT_RUN） |
| HOST-46 | 平台远程控制独立审批模型与拒绝审计边界 | 已完成本地纯审批模型（默认拒绝/自批/作用域/期限/旧主隔离）与审计拒绝；完整审批仍 `HOSTING_PLATFORM_CONTROL_NOT_FROZEN` 不执行（`evidence/HOST-46.md`；审批持久化/quorum/真实远程控制/独立安全审计仍 NOT_RUN，契约仍 DRAFT_NOT_FROZEN） |
| HOST-47 | Windows x64 包重建（含 HOST-42～46 远程命令）与真实双机 LAN HOST-42/43/44 验收尝试 | 已完成包重建与本机 Windows 原生回环冒烟（`evidence/HOST-47.md`；笔记本 192.168.124.18 无响应，真实双机 LAN 仍 BLOCKED/NOT_RUN） |
| HOST-48 | 会员取件持久 replay、审计事件与避免重复带宽扣减（HOST-43 保留风险补齐） | 已完成本地真实回环 mTLS 测试（`evidence/HOST-48.md`；内容流式落盘/并发压力/崩溃窗口/真实双机 LAN 仍 NOT_RUN） |
| HOST-49 | SSH 驱动双机自动化验收脚本（Linux 服务端 + Windows SSH 短客户端） | 已完成脚本/helper/自检与本机 PowerShell smoke（`evidence/HOST-49.md`；真实 SSH 双机与笔记本 OpenSSH 配置仍 BLOCKED/NOT_RUN） |
| HOST-50 | SSH 驱动真实双机 HOST-42/43/44 验收（反向隧道传输，无入站端口） | 已完成 run-11 三项真实双机 PASS（`evidence/HOST-50.md`；经 SSH 反向隧道承载端到端 mTLS，断电/弱网/容量/独立安全审计仍 NOT_RUN） |
| HOST-51 | 刷新含 HOST-48 的 Windows x64 包并 SSH 真实双机复跑 | 已完成包刷新与 run-1 三项真实双机 PASS（`evidence/HOST-51.md`；zip `6a3b7401...ff4`、cli `d1b7a945...f9c7`；断电/弱网/容量/独立安全审计仍 NOT_RUN） |
| HOST-52 | 真实双机 HOST-48 replay/冲突/撤销带宽账本验证 | 已完成 run-2 全部 PASS（账本重放/冲突/撤销前后不变、撤销后重放 `HOSTING_ASSIGNMENT_REVOKED`；`evidence/HOST-52.md`；断电/弱网/容量/独立安全审计仍 NOT_RUN） |
| HOST-53 | 会员取件 replay 与投递审计单事务提交 | 已完成 store 合同/会员回归与架构守卫（`evidence/HOST-53.md`；带宽/内容读取事务外、平台只读通道未接入、真实崩溃/双机故障仍 NOT_RUN） |
| HOST-54 | 平台只读远程运营 replay 与审计单事务提交 | 已完成核心/CLI/store/架构全量回归（122结果/448 passed/0 failed）；真实双机复跑因笔记本离线未执行（环境失败记录；`evidence/HOST-54.md`；断电/并发/弱网/独立审计仍 NOT_RUN） |
| HOST-55 | Windows x64 包刷新（含 HOST-53/54 原子提交）与新网络真实双机复跑 | 已完成包刷新、本机 smoke 与新网络 `10.0.0.142` 真实双机 HOST-42/43/44/HOST-48 全 PASS（`evidence/HOST-55.md`；断电/弱网/容量/独立审计仍 NOT_RUN） |
| HOST-56 | 远程托管通道并发连接上限与超限快速拒绝 | 已完成信号量准入/回收测试、architecture 43、新网络真实双机全 PASS、全量 ci-check 退出0（122结果/451 passed/0 failed/openspec127；`evidence/HOST-56.md`；仅全局并发上限，非 per-IP/速率限制，断电/弱网/容量/独立审计仍 NOT_RUN） |
| HOST-57 | 远程同操作并发幂等串行化 | 已完成 8 线程并发同操作测试（单次扣费/DELIVERED 1/REPLAYED 7）、architecture 44、新网络真实双机全 PASS、全量 ci-check 退出0（122结果/454 passed/0 failed/openspec127；`evidence/HOST-57.md`；仅单进程内串行化，多进程/断电/弱网/容量/独立审计仍 NOT_RUN） |
| HOST-58 | 平台远程事件读取预读与提交后无读窗口 | 已完成存储返回事件 ID、预读失败不持久化/保存后读失败注入测试、architecture 45、新网络真实双机全 PASS、全量 ci-check 退出0（122结果/458 passed/0 failed/openspec127；`evidence/HOST-58.md`；跨进程快照/断电/弱网/容量/独立审计仍 NOT_RUN） |
| HOST-59 | 桌面端 UI 多平台源目录 Phase 1 重构 | 前端迁出 desktop crate 至 `ui/`、manifest 单一清单/build.rs 嵌入、桌面 HTTP 适配器统一 apiRequest、清理旧 assets/重复键/死函数/token 头、ADR-020、architecture 46、全量 ci-check 退出0（122结果/460 passed/0 failed/openspec127；`evidence/HOST-59.md`；apps/web/android/ios、asend-api、Web 独立认证、Tauri/真机仍 NOT_RUN） |
