## 1. 文件帧
- [x] 1.1 帧 20～34 消息结构与严格 schema/编解码
- [x] 1.2 Manifest 嵌套 Entry 递归校验
- [x] 1.3 带限长帧编解码（控制 65536 / D 4MiB+1024）

## 2. 数据通道
- [x] 2.1 DATA_ALPN 与 DataChannel TLS 会话
- [x] 2.2 票据签发/60 秒过期/一次性消费/三次失败作废
- [x] 2.3 OPEN 首帧、BLOCK 写入、DATA_END 与 FileManager 应用
- [x] 2.4 大块（70,000 字节）验证与票据重放拒绝
- [x] 2.5 证据与 WORK 更新

## 3. 后续不在此卡
- [x] 3.1 控制面经 asend/1 编排 OFFER/MANIFEST/ACCEPT/COMMIT/SAVED/STATUS/RESUME（由 m0-3-transfer-control/transfer-recovery 实施）
- [ ] 3.2 RESUME 同 ID 重放/并发 BUSY/超时器/CANCEL 竞争
- [ ] 3.3 D 背压槽位、多任务公平、双机/断电/Windows/NFC
