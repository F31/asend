# m0-4-scheduler Specification

## Purpose
TBD - created by archiving change m0-4-scheduler. Update Purpose after archive.
## Requirements
### Requirement: 有界调度与优先级
系统 MUST 提供有界调度队列：P0 控制优先且每轮最多连续 16 项后服务普通队列；P1～P4 按 8:4:2:1 权重、4 KiB 基础量子 DRR 调度；同优先级内不同端点 MUST 轮转；在途项数不超过当前拥塞并发上限；提交时 MUST 预留控制/应用额度，完成或撤权/退出 MUST 归还。

#### Scenario: P0 突发与 DRR
- **WHEN** 同时排队 20 项 P0 与 20 项 P1
- **THEN** 前 16 项为 P0，第 17 项为 P1；等字节 P1/P2/P3/P4 首轮数量为 8/4/2/1

#### Scenario: 端点轮转与拥塞并发
- **WHEN** 同优先级 A/A/B/B 排队；或压力 62/67/83 后进入 L2 且原并发 8
- **THEN** 出队顺序 A、B、A、B；单批最多 4 项

### Requirement: 撤权与退出清理队列
撤权 MUST 仅丢弃该目标排队项并归还额度；退出开始后新普通提交 MUST 返回 BUSY；`pause_queued_on_shutdown` MUST 将剩余队列转暂停并归还应用/控制额度；检查点保存后完成退出，之后控制提交也 BUSY。

#### Scenario: 单目标撤权与退出
- **WHEN** 队列含 T1/T2 项后撤权 T1；或开始退出并暂停剩余 3 项
- **THEN** 仅 T1 项被清并归还额度；退出后新提交 BUSY、剩余项暂停、额度归零

