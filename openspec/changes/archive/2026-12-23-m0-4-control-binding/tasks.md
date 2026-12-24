## 1. 实现
- [x] 1.1 connection_id 与 ConnectionIo 转发
- [x] 1.2 FileManager control_id 列与 accept_on/accept_resume_on/consume_ticket_on/resume_at_on
- [x] 1.3 网络接收与 D OPEN 使用当前 C control_id

## 2. 验证
- [x] 2.1 原 C 重放/错 C 拒绝/错 C 票据/新 C 绑定测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 多 C 服务端接续编排、跨重启重连令牌、UI、正式基准/双机
