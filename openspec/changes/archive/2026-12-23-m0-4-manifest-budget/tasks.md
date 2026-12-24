## 1. 实现
- [x] 1.1 每页编码长度预留全局 manifest 预算，成功/错误释放
- [x] 1.2 超额 REJECT MANIFEST_BUDGET 与错误返回

## 2. 验证
- [x] 2.1 预算拒绝/不落库测试与成功归零断言；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 64MiB流式索引、默认入口强制挂接、CREDIT/暂停重入轮、正式基准/双机
