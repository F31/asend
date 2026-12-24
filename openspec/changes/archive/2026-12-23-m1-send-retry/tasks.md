## 1. 实现
- [x] 1.1 --retries/--retry-delay-ms 解析与范围校验
- [x] 1.2 连接/发送/回执有限重试与 attempt 日志
- [x] 1.3 三次尝试失败保持 Queued 测试与非法 retries 测试

## 2. 验证
- [x] 2.1 fmt/check/test/clippy/openspec 全量通过

## 3. 后续不在此卡
- [x] 3.1 后台重试队列/退避抖动/Unknown超时/取消/幂等冲突/多收件人/群组/配对/双机验收
