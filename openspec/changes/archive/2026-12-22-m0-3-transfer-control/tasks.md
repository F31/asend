## 1. 端到端编排
- [x] 1.1 发送 Offer/Manifest 分页、接收校验与 Accept
- [x] 1.2 D 通道 OPEN/票据/分块 BLOCK/DATA_END
- [x] 1.3 DataReady 屏障、Commit/SAVED 校验与原子发布
- [x] 1.4 10,000 字节文件回环端到端测试与证据

## 2. 后续不在此卡
- [x] 2.1 RESUME/RESUME_STATE 控制面恢复（由 m0-3-transfer-recovery 实施）
- [ ] 2.2 STATUS/STATE/CANCEL/REJECT 与错误帧回执
- [ ] 2.3 超时/断开 PAUSED 自动迁移、字节预算分页、D 背压
- [ ] 2.4 双机/断电/Windows/NFC/K06
