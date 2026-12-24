# m0-4-endpoint-drr Specification

## Purpose
TBD - created by archiving change m0-4-endpoint-drr. Update Purpose after archive.
## Requirements
### Requirement: 端点独立 DRR 状态
调度器 MUST 为每个端点维护独立 app DRR 队列与余额；对端点定向取批 MUST 只更新该端点状态；全局取批 MUST 在端点间轮转。

#### Scenario: 端点 A 消耗余额不影响端点 B
- **WHEN** 端点 A 取批耗尽自身 P2 份额后，端点 B 提交 P2 与 P3 并定向取批
- **THEN** B 的首项 MUST 为 P2，不被 A 的历史余额影响

#### Scenario: 既有权重与端点轮转
- **WHEN** 单端点四优先级各满队列或两端点同优先级队列全局取批
- **THEN** 仍保持 8/4/2/1 顺序与 A/B/A/B 端点轮转

