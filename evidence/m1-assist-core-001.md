# M0.4dn AI 辅助核心库级最小流程与负向约束

- 日期：2026-12-22
- 范围：`m1-assist-core`（推进 `m1-ai-assist` 2.2 与 2.3a）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；核心库测试
- 边界：**仅库级确定性辅助流程与边界测试；无真实模型/提供方/UI/公告修订/离线恢复/真实模型指标证据（NOT_RUN）。**

## 变更文件

- `crates/asend-core/src/assist.rs`（新增）与 `lib.rs` 导出：`Source/Citation/Claim/AssistDraft/ConfirmedDraft`、`DraftKind`、`SourceAccess`、`AssistError`；`generate_draft` 校验受众/源数量≤20/单源≤8192B/总≤32768B/源有效与可读，按句段生成带 `chars:start-end` 定位的 Claims；`open_citation`/`confirm_draft` 再核权，确认需显式 `confirmed=true`；撤回/失权/版本不符返回 `SourceUnavailable`；无自动发送/发布接口。
- `crates/asend-core/tests/m1_assist.rs`：3 个测试：冲突源逐段引用/未确认拒绝/确认；撤回后引用、确认、重生成失败与重选成功；空选材/空受众/超大/零源拒绝、指令文本仅作为被引数据返回。
- 任务：`m1-ai-assist` 2.2 勾选（库级辅助流程）；2.3 拆为 2.3a 核心负向（已勾选）与 2.3b 离线/恢复/UI/真实模型负向（未完成）；进度 5/8。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过（首次 fmt 未过，已修正） |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 172 通过（新增 3 核心测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过（修正测试 slice::from_ref 后） |
| `openspec validate --all --strict --no-interactive` | 0 | 123 passed, 0 failed |

- `m1-assist-core` 已归档并更新主 specs。

## 未测项/限制

- 未接真实模型/提供方/远程 API/本地推理；抽取仅句段确定性，不评估摘要语义质量/事实支持/遗漏率。
- 无 UI、公告发布/修订、持久临时结果、指标采集、离线/恢复路径；S1/S2/S3 与真实指标 NOT_RUN。
- 未做工具执行（明确无接口）；指令文本仅作为引用数据，不构成真实模型注入评估。

## 回退

- 删除 `crates/asend-core/src/assist.rs`、`tests/m1_assist.rs` 与 `lib.rs` 导出，删除 `m1-assist-core` 归档/证据并还原 `m1-ai-assist/tasks.md` 与 `WORK.md`。
