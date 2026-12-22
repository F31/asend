## 1. 恢复与状态
- [x] 1.1 DATA 断开转 PAUSED 并等待控制消息
- [x] 1.2 STATUS 返回 PAUSED/STATE 或 SAVED 原四字段
- [x] 1.3 RESUME 过时 epoch 回 STATE(STALE_EPOCH)
- [x] 1.4 合法 RESUME 区间列表/末标记/新代次票据/只补缺失块
- [x] 1.5 SAVED 后 Cancel/Resume 保持 Saved

## 2. 终态守卫与证据
- [x] 2.1 REJECT/CANCEL/暂停状态守卫单元测试
- [x] 2.2 端到端续传与控制面测试、证据与 WORK 更新

## 3. 后续不在此卡
- [ ] 3.1 等待 D 时并发 CANCEL/REJECT select 与错误帧发送
- [ ] 3.2 60s/30s 超时器、同 resume_id 重放、并发 RESUME BUSY、票据三失败关闭 D
- [ ] 3.3 D 背压、SOURCE_CHANGED、双机/断电/Windows/NFC、M0.4
