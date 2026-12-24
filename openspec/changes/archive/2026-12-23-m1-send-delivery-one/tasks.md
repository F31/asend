## 1. 实现
- [x] 1.1 MessageStore.complete_local_write 状态转换与幂等/错误边界
- [x] 1.2 send --delivery 1 解析、不等待回执、输出与持久化
- [x] 1.3 等级1端到端/节点receipt=false/重启计数测试与非法值更新

## 2. 验证
- [x] 2.1 fmt/check/test/clippy/openspec 全量通过

## 3. 后续不在此卡
- [x] 3.1 等级1失败/重发/超时语义、多收件人/群组/配对/双机验收
