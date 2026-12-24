## Why

D02 P08: 一次性票据绑定双端、任务、清单、代次和当前 C；同一 resume_id 仅在原 C 且票据仍有效未消费时重放原区间与 ACCEPT，否则返回 STATE 查询后用新 ID。此前票据/恢复重放只按任务状态，可被同一发送身份的新控制连接重放。

## What Changes

- BusinessConnection 暴露 connection_id()=initiator_nonce||responder_nonce（双方一致、每次握手随机唯一）；ConnectionIo 转发。
- transfers 与 transfer_resumes 增 control_id 列（默认 32 零兼容直调单测）。
- FileManager 新增 accept_on/accept_resume_on/consume_ticket_on/resume_at_on：accept 与 accept_resume 绑定当前 C；consume_ticket_on 校验票据 owner；resume_at_on 新恢复绑定当前 C 而重放要求原 C 且票据 owner 匹配；旧入口传零保持兼容。
- 接收/数据 OPEN 路径使用连接 control_id（DataChannel::receive_open_on），新增原 C 重放与错 C 票据测试。

## Capabilities
### New Capabilities
- `m0-4-control-binding`: 票据与 RESUME 重放绑定原控制连接身份。

## Impact
- 修改 `business.rs`、`connection_io.rs`、`data.rs`、`files.rs`、`transfer/receive.rs`、测试；更新 WORK/OpenSpec。
