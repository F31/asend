# 群组托管与平台托管实施计划

- 日期：2026-12-26
- 状态：HOST-00～HOST-18 本地实施与证据收口完成；真实双机/故障/容量与 3.1 验收仍 NOT_RUN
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
