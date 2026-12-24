## 1. 基准入口
- [x] 1.1 `m0-accept` 参数解析与每轮隔离环境
- [x] 1.2 并发 scheduled 文件传输与 BusinessDuplex Ping/Pong 延迟统计
- [x] 1.3 每轮指标输出、失败聚合与退出码

## 2. 验证
- [x] 2.1 本地回环冒烟运行与证据
- [x] 2.2a 本机回环 10 GB/10000/3 轮规模运行与指标记录（failures=0；由 evidence/m0-4-formal-bench-001.md）
- [x] 2.2b 双机验收（NOT_RUN；由 m0-residual-backlog 3.1 持续跟踪）
