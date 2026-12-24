## 1. 等待 D 控制并发
- [x] 1.1 pin accept future 与控制接收 select（control 优先）
- [x] 1.2 STATUS 回复继续等待 / CANCEL 状态与 STATE 后结束
- [x] 1.3 业务 write_frame 补 flush

## 2. 验证
- [x] 2.1 等待 D 时 STATUS 后 CANCEL 测试与证据

## 3. 后续不在此卡
- [x] 3.1 WRITING/CHECK/READY 并发控制、30s/60s 状态机超时器
- [x] 3.2 RESUME 重放/并发 BUSY、正式基准/双机
