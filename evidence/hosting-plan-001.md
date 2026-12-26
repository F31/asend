# HOST-00 前置门禁、边界与平台远程控制面决策记录

2026-12-26，任务 **HOST-00**（按 `openspec/changes/m1-hosting-grant/implementation-plan.md` 的首卡）。基线 `ca4f7b8`；分支 `main`；保留原未跟踪 `evidence/UI-GUIDE-01/` 不动。本轮仅文档/规划/证据，无产品源码、测试、schema、协议或依赖改动；未提交、未推送。

## 1. 前置门禁与当前边界

- `openspec/changes/m1-node-runtime/tasks.md`：2.4b（ND01/ND02/ND41 与既有 r2 真实双机/断电/Windows/独立实现全套回归）与 3.1 联合验收仍未勾选，继续保持 `NOT_RUN`。
- `openspec/changes/m1-hosting-grant/tasks.md`：2.1 设计评审已有；本轮新增并勾选 2.1a HOST-00；2.2/2.3/2.4/3.1 仍未开始/未勾选。
- `openspec/changes/m1-desktop-v0102-loop/tasks.md`：D3.8 HOSTING/RECOVERY 托管与恢复动作仍受后续阶段门禁，未开始。
- 现有桌面 `/api/v1/hosting`、`/api/v1/recovery` 仍返回缺条件投影；群管理“群组托管”仍为禁用/未开放，未伪造可用或健康状态。
- 远程平台控制面尚无冻结契约/ADR 产品实现；`X101` 仍仅隔离行为模型，不进入生产能力协商。

## 2. 本轮决策产出

1. **`docs/adr/ADR-006-hosting-grant-boundaries.md`**
   - 自托管与平台托管共用同一套 grant/assignment/lease/object/event 模型；平台是独立受托 `service_subject`，不是群主/超级管理员；默认关闭第三方上传/中继/公网入口。
   - 双层授权：`device_allow` + `group_delegation` 取交集生成 `runtime_permit`，带期限、revision、device/instance generation、租户与操作记录；每次动作重新核验。
   - MVP 群委派权限：仅当前本机已认证且具备真实群管理权限的调用者，记录明确用户确认与 `operation_id`；不宣称多人审批/群主签名，治理审批留给后续。
   - 持久化：新增独立 `hosting.sqlite` schema v1，经 `HostingRepository` 端口与 `asend-store-sqlite` 适配器实现；不改 `messages.db`/`files.sqlite` schema；kernel 纯领域/端口，core 编排，desktop/CLI 仅适配。
   - 单写与迁移：租约/revision/writer_generation；`ACTIVE→FROZEN→STAGED→ACTIVATED→RECONCILING`，无法证明旧主隔离进入 `BLOCKED`；旧代次拒绝写入，禁止从旧快照回切。
   - 撤销/清理、`F ≥ R+B+H` 容量准入、健康检查项分开、平台租户隔离/审计脱敏、默认关闭与回退策略均已冻结。
2. **`docs/adr/ADR-007-hosting-remote-control.md`**
   - HOST-01～HOST-08 先做 transport-neutral 领域/应用服务与本地/受控运营适配；远程平台控制面必须新增独立 ADR/契约并评审。
   - 不得未经契约冻结向原生 r2 帧/ALPN 增字段、把 X101 当生产能力、把托管命令塞入 Envelope 任意字段、用 loopback token 当远程认证或默认开放公网。
   - 远程平台真实跨机/公网/独立实现等保持 `NOT_RUN`，不把同机环回写成真实平台验收。
3. **`openspec/changes/m1-hosting-grant/implementation-plan.md`**
   - 固定 HOST-00～HOST-10 顺序、每卡目标/关键红灯/验收、架构原则、模块边界、验收映射与 HOST-01 首条执行指令。
4. **`openspec/changes/m1-hosting-grant/tasks.md`**
   - 新增并勾选 2.1a HOST-00；2.2+ 保持未勾选/NOT_RUN。

## 3. 架构原则落实

- 单一职责/高内聚：领域与端口在 kernel，schema/事务/队列只在 store-sqlite，流程编排在 core `AppService`，HTTP/CLI/UI 只做适配展示。
- 低耦合/依赖倒置：`AppService` 依赖 `HostingRepository` 与现有群/文件/绑定/操作端口，不直接访问 SQLite/网络/UI。
- 轻量化：独立 `hosting.sqlite` schema v1，不新增外部 crate/服务/协调集群/MQ/缓存，不改既有消息/文件数据库。
- 组件化/可扩展：自托管与平台托管共用模型，`provider_kind`/`tenant_id`/`service_subject`/`instance_generation` 扩展而不分叉；远程控制适配器后置。
- 可视化/诚实：动态分项健康与缺失原因、禁用时明确未开放；未校验副本/未隔离旧主/无取件路径不能显示健康/已保存/可接管。
- 安全/可靠/可维护：显式 opt-in、默认关闭、严格鉴权/输入、幂等操作、租户隔离、日志脱敏、损坏/只读拒绝、租约代次与失败测试/证据门槛。

## 4. 验证结果

- `openspec validate --all --strict --no-interactive`：退出 **0**（127 passed, 0 failed）。
- `git diff --check`：退出 **0**。
- 本轮无产品代码/测试改动，未运行 cargo build/test/clippy（沿用最近完整 `ci-check`：`ca4f7b8` 提交前 81 结果/308 passed、openspec 127 passed）。

## 5. 未测项（NOT_RUN）

- HOST-01～HOST-10 全部产品实现、负向/恢复测试、真实浏览器与真实平台运营闭环尚未开始。
- `m1-node-runtime` 2.4b/3.1 真实双机/断电/Windows/独立实现门禁仍 `NOT_RUN`。
- ND06/ND07/ND08/ND12/ND13/ND14/ND39/ND42/ND45/ND46/ND47 与附件25故障/容量真实证据未执行。
- 远程平台控制面契约、真实跨机平台节点、公网入口、租户隔离真实部署、平台数据加密/保留/运维访问真实演练未执行。
- 真实 Tauri/WebView、移动真机、macOS、真实弱网/断电/发布签名等既有环境项仍 `NOT_RUN`。

## 6. 回退方式

删除 `docs/adr/ADR-006-hosting-grant-boundaries.md`、`docs/adr/ADR-007-hosting-remote-control.md`、`openspec/changes/m1-hosting-grant/implementation-plan.md`、`evidence/hosting-plan-001.md`，还原 `openspec/changes/m1-hosting-grant/tasks.md` 的 2.1a 行并删除 `WORK.md` 本轮记录。无产品/数据/schema/协议变更，不触碰既有证据与 `evidence/UI-GUIDE-01/`。

## 7. 下一步

按 `implementation-plan.md` 执行 **HOST-01**：先写失败测试，新增 kernel 托管领域/端口与独立 `hosting.sqlite` schema v1 适配器；不改既有数据库 schema，不新增外部依赖；完成后单卡停止并报告。本轮不自动提交、不推送。
