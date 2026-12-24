## 1. 实现
- [x] 1.1 可选 --message-id/--conversation-id 解析与固定ID
- [x] 1.2 prepare_outbound 发送前落库与连接失败保留 Queued
- [x] 1.3 apply_receipt/Delivered 校验与 state=delivered 输出
- [x] 1.4 成功持久状态查询测试与连接失败 Queued 测试

## 2. 验证
- [x] 2.1 fmt/check/test/clippy/openspec 全量通过

## 3. 后续不在此卡
- [x] 3.1 自动重试/队列扫描/Unknown超时/取消/多收件人/群组/配对流程/双机验收
