## 1. 实现
- [x] 1.1 内部控制接收超时包装
- [x] 1.2 ACCEPT/恢复回复/恢复ACCEPT/DATA_READY/SAVED 接入 TransferTimeouts
- [x] 1.3 公共默认与 `_with_timeouts` direct/scheduled API

## 2. 验证
- [x] 2.1 发送端 ACCEPT 超时测试；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 恢复回复/READY/SAVED 独立网络超时测试、REJECT、CHECK异步60s、正式基准/双机
