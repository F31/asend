## 1. 实现
- [x] 1.1 CreditWindow limit/used/anomalies 与 grant 等值/回退/增长/溢出/越窗
- [x] 1.2 consume 字节窗口与剩余额度

## 2. 验证
- [x] 2.1 读取 reference credit.json 5 条向量并覆盖异常、越窗、溢出；fmt/check/test/clippy/openspec

## 3. 后续不在此卡
- [x] 3.1 stream_v1 响应流会话接线、自动 CREDIT、D 文件叠加窗口、正式基准/双机
