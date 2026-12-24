## 1. 实现
- [x] 1.1 JoinSet 并发在线目标 connect+exchange（含 scheduled 路径）
- [x] 1.2 按目标顺序应用绑定激活与 deliveries/receipts

## 2. 验证
- [x] 2.1 慢目标并发计时测试与既有群分发测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 并发上限/限流、共享binding并发合并、批量DB事务、正式基准/双机
