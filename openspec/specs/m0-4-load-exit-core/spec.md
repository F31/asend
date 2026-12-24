# m0-4-load-exit-core Specification

## Purpose
TBD - created by archiving change m0-4-load-exit-core. Update Purpose after archive.
## Requirements
### Requirement: 拥塞分级与迟滞
系统 MUST 按压力 U 映射 L0～L4（阈值 0/40/60/80/95）；MUST 连续 3 个窗口高于当前等级时晋升至三窗支持的最低等级；MUST 连续 10 个窗口严格低于当前下界减 10 才降一级；进入 L2+ 并发上限减半且至少 1；强制 L4 在持续 U=20 时 40 窗口恢复 L0；L0 稳定步进恢复并发槽。

#### Scenario: 62/67/83 与 ST15
- **WHEN** L0 观测 62、67、83；或强制 L4 后连续 40 窗口 U=20
- **THEN** 前者晋升 L2，后者依次 L3/L2/L1/L0 恢复

### Requirement: 有界额度无部分预留
系统 MUST 分离控制保留 256 项/256 KiB、应用全局 512 项/2 MiB 与单端点 64 项/256 KiB、文件块 Tx/Rx 各 4 槽且每槽 ≤4 MiB、清单 2 MiB；任一上限命中 MUST 拒绝新增且不产生部分占用；释放后额度归零。

#### Scenario: 上限拒绝与释放
- **WHEN** 任一类别超出上限
- **THEN** 返回对应错误且已占用计数不变；RAII 释放后恢复可用

### Requirement: 撤权停发与退出排空
撤权后 MUST 拒绝该目标的新的写入检查；退出开始后 MUST 拒绝新入队并撤销发送许可，未完成项 MUST 转暂停而非自动改投，保存检查点后才进入 STOPPED；混合回环 MUST 记录延迟分位、峰值额度与失败数，且撤权后授权写为 0。

#### Scenario: 混合流量中撤权与退出
- **WHEN** 同时发送消息/控制样本与文件块，第 5 块后撤权并执行退出状态机
- **THEN** 撤权后新写 0 次、接收端只落已发块并 PAUSED、退出后新入队 BUSY、未完成项 PAUSED

