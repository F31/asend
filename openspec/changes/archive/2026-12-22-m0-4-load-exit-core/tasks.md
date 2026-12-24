## 1. 过载与额度
- [x] 1.1 拥塞 L0～L4 阈值/三窗晋升/十窗恢复/并发减半/ST15
- [x] 1.2 pressure_value 观察量计算
- [x] 1.3 NodeBudget 控制/应用/单端点/文件槽/清单额度与 RAII

## 2. 撤权与退出
- [x] 2.1 RevocationGate 拒写与撤权零新授权写
- [x] 2.2 ShutdownController 拒新入队/暂停未完成/检查点门
- [x] 2.3 混合回环测量与撤权停发记录

## 3. 后续不在此卡
- [x] 3.1 实时调度器接入拥塞自动分级与额度采样（C/M 由 m0-4-scheduler/pressure-driver 实施；D 通道/周期采样仍见 m0-residual-backlog）
- [ ] 3.2 全发送路径撤权门与进程退出接入
- [ ] 3.3 正式 10GB/10000/3 轮基准、双机/断电/Windows/NFC/独立实现、M0 复核
