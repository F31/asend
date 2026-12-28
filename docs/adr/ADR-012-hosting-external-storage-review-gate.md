# ADR-012 托管外部存储/CDN 准入评审门禁（ND39 / HOST-45）

- 日期：2026-12-27
- 状态：已采纳（HOST-45 / ND39 外部存储准入评审门禁；未选择外部产品、未新增外部依赖）
- 范围：在 ADR-008 严格撤销硬条件之上，明确外部对象存储/CDN 适配器的依赖/许可证/平台/体积评审字段、显式 opt-in 默认关闭与运行期准入拒绝；对应 D04-45 与 `cases101.csv` ND39
- 关联：`ADR-008-hosting-storage-adapter-decision.md`、`ADR-011-hosting-cross-machine-contract-proposal.md`、`openspec/changes/m1-hosting-grant/implementation-plan.md`

## 1. 问题

ADR-008 已把严格撤销硬条件变成可执行候选筛选：逐请求授权、`Immediate` 撤销传播、`max_cache_ttl_ms=0`、明确地域、`HostOnly` 明文；不满足的适配器不选入严格候选，无合格候选不自动降级/扩容。但 HOST-45 还要求外部对象存储/CDN 适配器单独完成依赖、许可证、平台与体积评审，并明确不得默认开启。仅凭能力声明不足以阻止把未评审的外部适配器通过注入路径默认启用；需要有可测试的默认关闭与评审缺口拒绝边界。

真实外部对象存储/CDN 的撤销传播、缓存清空期限与地域证据仍不能由本地布尔声明代替；本卡只建立本地准入与评审门禁，不选任何外部产品、不实现外部网络适配器，也不声称真实外部证据已通过。

## 2. 候选与依赖/许可证/平台/体积评审

| 候选类别 | 依赖与许可证 | 平台与体积 | 本轮结论 |
|---|---|---|---|
| 外部对象存储适配器 | 未选定产品，未新增依赖/不改许可证 | 未评估，未新增包体 | 不选入、不启用、不接入 |
| CDN 边缘适配器 | 未选定产品，未新增依赖/不改许可证 | 未评估，未新增包体 | 不选入、不启用、不接入 |
| 本地受控 `FileHostingContentStore` | 沿用既有零新增依赖 | 现有平台，零新增包体 | 唯一继续选用的生产适配器（ADR-008/ADR-010） |

- 本轮不加入任何外部 SDK、HTTP 客户端或云存储 crate；`asend-kernel`/`asend-core` 依赖清单、许可证义务、支持平台与二进制体积影响保持现有状态。
- 未来引入具体外部适配器前，必须另立评审卡完成产品候选、依赖许可证、支持平台、二进制/运行体积、安全与真实撤销传播/缓存期限/地域证据评审；未通过前不得提供默认开启入口。

## 3. 决定

1. **严格撤销硬条件优先且不变**：外部候选仍先经 `evaluate_hosting_storage_candidate(..., StrictRevocation)` 逐项检查；不满足时继续返回既有 `HOSTING_STORAGE_*` 拒绝码，不因启用开关或评审材料而绕过。
2. **评审字段显式化**：`HostingExternalStorageReview` 必须声明 `adapter_label`、`dependency`、`license`、非空 `platforms` 与大于零的 `binary_size_impact_bytes`；缺失、空值、非法字符、平台列表非法或体积影响为零视为未证明，返回 `HOSTING_STORAGE_REVIEW_UNPROVEN`。
3. **默认关闭与显式 opt-in**：
   - `AppService` 新增 `hosting_external_storage_enabled`（默认 `false`）与 `hosting_external_storage_review`（默认 `None`），仅通过显式 builder 方法设置；
   - 外部适配器即使能力声明满足严格撤销，在默认策略下也返回 `HOSTING_EXTERNAL_STORAGE_DISABLED`；开启但缺少/不完整评审返回 `HOSTING_STORAGE_REVIEW_UNPROVEN`；写入/取件在读取/写入适配器前统一复核并拒绝；
   - 不新增隐式环境变量、配置文件或 CLI 默认启用路径；本地 `FileHostingContentStore` 不受外部评审/开关影响。
4. **不自动降级/扩容**：无合格外部候选或门禁拒绝时不切换到不满足严格撤销的适配器、不扩大权限或默认启用本地替代方案以掩盖外部失败；外部存储成功不等于原生终端 `SAVED`，取件仍返回 `member_saved=false` 与独立 `FILE_COMMIT_BARRIER_REQUIRED` 语义。
5. **真实外部证据保持 `NOT_RUN`**：当前测试使用注入的内存严格合规外部存储验证本地门禁，不代表真实外部对象存储/CDN、云端撤销传播、缓存清空、跨地域或多租户部署通过。

## 4. 验证结果

- 先写失败测试：`asend-kernel/tests/hosting_external_storage_review.rs` 2 项（严格合规外部默认关闭、缺/非法依赖许可证平台体积评审拒绝、显式开启+完整评审才允许、本地存储不受影响、严格撤销优先）与 `asend-core/tests/hosting_external_storage_gate.rs` 1 项（默认关闭拒绝写入且不触达适配器、缺/非法评审拒绝、显式开启+完整评审可写读、重新以默认关闭打开后读前拒绝且不触达适配器）；实现前编译失败退出 101，日志见 `evidence/HOST-45/`。
- 实现后定向测试、既有 HOST-13 存储适配器测试、architecture 守卫、`cargo fmt --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`./scripts/ci-check.sh`、`openspec validate --all --strict`、`git diff --check` 结果见 `evidence/HOST-45.md`。
- 真实外部对象存储/CDN 撤销传播、缓存期限、地域与部署证据仍为 `NOT_RUN`。

## 5. 体积与运行影响

- 代码仅增加少量纯领域校验与两个默认关闭字段，不引入外部 crate、网络访问、线程或后台任务；不修改 `hosting.sqlite` schema、`messages.db`/`files.sqlite`、r2 协议或既有对象存储数据路径。
- 默认行为与体积不变；显式开启外部适配器仍需未来真实适配器、依赖/许可证/平台/体积评审与真实环境证据。

## 6. 可逆退出

- 删除 `docs/adr/ADR-012-hosting-external-storage-review-gate.md`、`evidence/HOST-45*` 与 `WORK.md`/计划/评审记录中的 HOST-45 增补；
- 移除 kernel `HostingExternalStorageReview`、`evaluate_hosting_external_storage_candidate`、两个新增拒绝变体与原因码，还原 `AppService` 外部存储开关/评审字段与 builder、core 决策调用及两个新增测试/architecture 守卫；
- 不触碰既有 `messages.db`/`files.sqlite`/`hosting.sqlite` schema、r2 协议、历史证据与 `evidence/UI-GUIDE-01/`。
