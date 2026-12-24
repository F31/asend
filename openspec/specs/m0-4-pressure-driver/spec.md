# m0-4-pressure-driver Specification

## Purpose
TBD - created by archiving change m0-4-pressure-driver. Update Purpose after archive.
## Requirements
### Requirement: 自动压力采样
调度器 MUST 由队列项、排队字节、单端点占用、在途并发与最老等待计算压力 U 并调用拥塞观察；连续三窗高压力 MUST 按 K05.5 晋升并降低并发；清空或压力降低连续十窗 MUST 降级。

#### Scenario: 满端点与最老等待
- **WHEN** 单端点 64 项×4096 字节排队并连续采样；或控制项等待 4000ms 连续采样
- **THEN** 三窗后晋升 L4 且并发 8→4；清空后 10 窗降 L3

### Requirement: 调度批次发送真实业务连接
驱动 MUST 从调度器取批并实际写入业务连接；发送前 MUST 复检退出生命周期与目标撤权；完成或丢弃 MUST 释放额度；批后 MUST 采样压力；退出暂停项 MUST 不发送，checkpoint 后进入 STOPPED。

#### Scenario: 撤权项不发送与退出暂停
- **WHEN** 队列含 receiver 与 revoked_target 项后撤权 revoked_target，随后 pump；再提交一项并 begin_shutdown/pause
- **THEN** 仅 receiver 项与控制项实际发送；暂停项不发送；完成后额度归零、峰值≥1；Stopped 后新提交 Busy

