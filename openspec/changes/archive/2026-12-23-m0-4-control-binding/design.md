## Context
FileManager 以 local/origin/endpoint/transfer 为键；网络层单 receive 调用绑定一个 C，但没有持久/校验原 C 标识。Hello/Agree 已协商随机 session_nonce。

## Goals / Non-Goals
**Goals:** 用每连接随机 nonce 对作为 control_id；ACCEPT/恢复 ACCEPT 更新 owner；OPEN 消费票据校验当前 C；同 resume_id 重放校验 owner 与原 C；新 resume 可由新 C 发起并绑定之；直接单测旧入口兼容零 owner。
**Non-Goals:** 多 C 会话编排/新 C 接续 RESUME 的完整服务端循环、跨重启 C 重连令牌、UI、正式基准/双机。

## Decisions
1. connection_id = negotiated.initiator_nonce || negotiated.responder_nonce（双端同值、握手随机）。
2. transfers.control_id 记录当前票据 owner；transfer_resumes.control_id 记录各 resume_id 的原 C。
3. accept_on/accept_resume_on 设 owner；consume_ticket_on 校验 owner；resume_at_on 新 ID 写入 owner，重放要求 resume owner 与票据 owner 都等于当前 control_id，否则 InvalidState（接收侧转 STATE）。
4. 保留无 control 参数旧 API 为全零 control_id，兼容既有单测/工具；网络接收一律走 _on。
