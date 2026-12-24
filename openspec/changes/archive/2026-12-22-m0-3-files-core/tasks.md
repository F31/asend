## 1. 清单与摘要
- [x] 1.1 ManifestEntry/FileManifest 校验（路径/顺序/父目录/块长/总量）
- [x] 1.2 BLAKE3 manifest_id/final_digest/block digest

## 2. 块与屏障
- [x] 2.1 对齐/末块/重复幂等/异文 ID_CONFLICT/跳块 OUT_OF_ORDER/摘要错误
- [x] 2.2 DATA_END 覆盖检查与 READY 屏障，READY 前提交拒绝

## 3. 提交与恢复
- [x] 3.1 提交意图/原子 rename/SAVED 与目标已存在拒绝
- [x] 3.2 中断恢复 PAUSED+RESUME 新代次与区间
- [x] 3.3 改名前后崩溃与丢失 SAVED 对账
- [x] 3.4 证据与应用更新

## 4. 后续不在此卡
- [x] 4.1 Frame 20～34 编解码与 C/D 通道接入（由 m0-3-files-wire 实施）
- [ ] 4.2 票据一次性消费/三失败作废/并发 BUSY/超时器/取消矩阵
- [ ] 4.3 NFC/K06 平台路径限制、Windows、双机与断电耐久
