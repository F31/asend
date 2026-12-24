## Context
当前接收在清单验证后直接 create_offer/accept 并发 ACCEPT；规格要求最多 300 秒人工确认窗口，且未接受前控制断开丢弃邀请。

## Goals / Non-Goals
**Goals:** 可注入异步确认回调；默认 300s 超时；拒绝/超时/控制断开不落库；确认后正常 ACCEPT；发送端等待 ACCEPT 用 confirm 时限。
**Non-Goals:** UI 交互、策略/权限完整模型；原 C 身份严格绑定（拆分 2.2b2b2b2b）；正式基准/双机。

## Decisions
1. `ManifestConfirmation::confirm(&self, &manifest) -> Pin<Box<dyn Future<Output=Result<(), &'static str>> + Send + '_>>`，便于 UI/异步调用方接入。
2. 确认位于清单条数/摘要/策略校验后、create_offer/accept 前；select 同时监听确认 future、confirm 定时器与控制面；STATUS 回 LIST，其他控制消息/断开丢弃待确认，超过时限发 REJECT CONFIRM_TIMEOUT。
3. 拒绝错误码经 REJECT 返回并返回 FileError::Rejected(code)；新增 Option<&dyn ManifestConfirmation> 传至 receive_file_transfer_io，旧入口传 None 保持自动接受。
4. TransferTimeouts.confirm 默认 300s；send_file_transfer_io 等待 ACCEPT 改为 confirm 时限。
