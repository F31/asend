# m0-4-endpoint-isolation Specification

## Purpose
TBD - created by archiving change m0-4-endpoint-isolation. Update Purpose after archive.
## Requirements
### Requirement: 按端点隔离取批
调度器 MUST 提供按端点取批接口，且 MUST NOT 返回其他端点的控制、应用或数据工作；未取出的其他端点工作与额度 MUST 保持。

#### Scenario: 两端点隔离取批
- **WHEN** 同调度器排队 A、B 两端点的控制/应用/数据项
- **THEN** `drain_batch_for(A)` 仅返回 A 的控制/应用项，`drain_data_batch_for(B)` 仅返回 B 数据项；另一端点剩余项与额度不变

### Requirement: 端点范围驱动
驱动 MUST 提供端点范围业务/数据泵送；文件传输调度模式 MUST 只泵送当前连接端点的工作，不消费其他端点队列。

#### Scenario: 调度传输不消费他端点
- **WHEN** 发送侧调度器预置另一端点控制项后执行 scheduled 文件传输
- **THEN** 传输成功且另一端点控制项仍在队列/额度中，未被发送连接消费

