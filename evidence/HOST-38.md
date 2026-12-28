# HOST-38 跨机托管契约评审记录与阶段化实现卡拆分

2026-12-27，任务 **HOST-38**（承接 HOST-37：对 ADR-011 做仓库内角色评审、修订阻断项并拆分阶段化实现卡；仅 Phase 0 获准准备实施，整体仍 `PROPOSED_NOT_FROZEN`/`DRAFT_NOT_FROZEN`）。工作区含 HOST-19～HOST-37 未提交改动；未提交、未推送。

## 1. 目标与评审范围

- 评审 `docs/adr/ADR-011-hosting-cross-machine-contract-proposal.md` 与远程控制草案，覆盖产品可用状态、架构边界、安全授权、UX 状态映射与 TDD 就绪；
- 明确性质：仓库内 AI 角色评审记录，**非独立外部人工安全审计**；wire/传输/远程写不因此放行。

## 2. 红灯（test-first 文档守卫）

- 新增 `crates/asend-core/tests/architecture.rs::hosting_cross_machine_contract_review_records_blockers_and_phased_cards`：断言评审记录存在且含 `HOST-38`、`APPROVED_FOR_PHASE0_IMPLEMENTATION`、`PROPOSED_NOT_FROZEN`、`DRAFT_NOT_FROZEN`、`NOT_RUN`、HOST-39～HOST-46、replay/schema、SAVED/FILE_COMMIT_BARRIER_COMPLETED、old_writer_isolated、独立审批；断言 ADR-011 记录 HOST-38 修订与 Phase 0 边界；
- 实现前因评审文件不存在导致编译失败退出 **101**（`evidence/HOST-38/red-architecture.log`）。

## 3. 评审结论与修订

新增 `openspec/changes/m1-hosting-grant/cross-machine-contract-review.md`，并在 ADR-011 追加第 7 节：

- 阻断项处置：
  - F1 会员授权来源：Phase 0 逻辑字段用提供方本机权威群成员记录（active 成员/endpoint/epoch）+ 三层 grant 交集；成员用 endpoint TLS 身份；不自动跨节点名册复制、不凭昵称/IP、不平台代签；名册同步另立卡；
  - F2 replay/schema：持久幂等/防重放表与 `hosting.sqlite` schema 显式迁移拆 HOST-41，通过前禁止开启远程传输；Phase 0 不持久化/不接网络；
  - F3 wire/版本：独立 wire 附录+纯 codec 拆 HOST-40，不改 r2 帧/ALPN/Envelope/X101；当前不启动；
  - F4 TDD 映射：每阶段列红灯/负向/恢复/证据门槛；
  - F5 UX 状态：D05-51～54 的准备中/待核实/来源失联/许可过期/授权停止/部分待核实映射逻辑原因码，结果未知不得成功，传输完成不替代会员 `SAVED`，撤销停用不显示全部删除；
  - F6 范围与审批：拆为 HOST-39～HOST-46；平台远程写/接管/租约回收需**独立审批**模型，当前仍拒绝且 `NOT_FROZEN`；
  - F7/F8 占位数值与外部存储选型推迟到对应卡评审，不提前拍数/选依赖。
- 阶段卡拆分：
  - Phase 0 **HOST-39**（已批准准备实施）：纯逻辑契约模型与校验，无网络/wire/schema/UI；
  - Phase 1 HOST-40 wire 契约附录+纯 codec（NOT_RUN）；
  - Phase 2 HOST-41 持久 replay/幂等与 `hosting.sqlite` schema 迁移（NOT_RUN）；
  - Phase 3 HOST-42 远程只读平台运营传输（NOT_RUN）；
  - Phase 4 HOST-43 会员跨机取件 ND45（NOT_RUN，真实 SAVED/FILE_COMMIT_BARRIER_COMPLETED 屏障）；
  - Phase 5 HOST-44 协传 ND46/47 与真实限速 ND42（NOT_RUN）；
  - Phase 6 HOST-45 外部存储/CDN ND39（NOT_RUN）；
  - Phase 7 HOST-46 平台远程写/接管/租约回收独立审批（NOT_RUN）。
- 评审结论：`APPROVED_FOR_PHASE0_IMPLEMENTATION`；整体契约仍 `PROPOSED_NOT_FROZEN`，远程控制仍 `DRAFT_NOT_FROZEN`，真实跨机 HOSTING ND 与附件25 仍 `BLOCKED/NOT_RUN`，`tasks.md` 2.2/2.3/2.4/3.1 未勾。

## 4. 验证结果

- `cargo test -p asend-core --test architecture --locked --offline`：退出 **0**，**31 passed**（`evidence/HOST-38/green-architecture.log`）；红灯 `red-architecture.log`（退出 101）；
- `cargo fmt --all -- --check`：退出 0（`fmt.log`）；
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 0（`clippy.log`）；
- `openspec validate --all --strict`：127 passed（`openspec.log`）；
- `git diff --check`：退出 0（`diff-check.log`）；
- 未改产品运行时/协议/schema/数据库；未重跑全量 ci-check（仅文档与测试守卫）。

## 5. 边界与 NOT_RUN

- HOST-39 尚未实现；HOST-40～HOST-46 全部 `NOT_RUN`；
- 真实跨机 HOSTING ND06～ND47、附件25、独立实现负向样本、真实安全评审、断电/弱网/满盘/Windows/macOS 跨机托管证据仍 `BLOCKED/NOT_RUN`；
- 本次评审为仓库内 AI 角色评审，不替代 Phase 3+ 传输上线前的独立评审/安全审计。

## 6. 回退方式

- 删除 `openspec/changes/m1-hosting-grant/cross-machine-contract-review.md`、`evidence/HOST-38.md`、`evidence/HOST-38/`、ADR-011 第 7 节与 `WORK.md` 对应记录；
- 移除 `crates/asend-core/tests/architecture.rs` 新增的 `hosting_cross_machine_contract_review_records_blockers_and_phased_cards` 测试（恢复 30 项）；
- 不涉及产品运行时/schema/协议/历史证据或 `evidence/UI-GUIDE-01/`。
