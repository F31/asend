## Why

AI 辅助需要最小辅助流程原型验证“人工选材→引用→再核权→显式确认/失权失效”边界；先用确定性库级流程，不接真实模型/UI。

## What Changes

- 新增 `asend_core::assist`：Source/Citation/Claim/AssistDraft/ConfirmedDraft、DraftKind、SourceAccess trait、AssistError；generate_draft 校验受众/选材数量/总大小/来源有效与可见性，将选定文本按句段生成逐段 Claim+字符定位 Citation；open_citation 校验 source/version 与再核权；confirm_draft 要求显式 confirmed=true 并重验全部引用，撤回/失权返回 SourceUnavailable；不提供自动发送接口。
- 测试：冲突时间源逐条引用、未确认拒绝、确认返回相同 Claims；撤回源后引用/确认/重生成失败、重新选材成功；空选材/空受众/超大/零来源拒绝；指令文本仅作为待引数据返回（无工具/发送副作用）。
- 任务：m1-ai-assist 2.2 勾选（库级辅助流程，无 UI/真实模型）；2.3 拆为 2.3a 核心权限/撤权/边界/注入负向（已勾选）与 2.3b 离线恢复/UI/真实模型负向（未完成）。

## Capabilities
### New Capabilities
- `m1-assist-core`: AI 辅助核心库级最小流程与负向约束。

## Impact
- 新增 `crates/asend-core/src/assist.rs`、测试 `tests/m1_assist.rs`、lib 导出；更新 WORK/OpenSpec。
