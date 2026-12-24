# m1-node-runtime-core Specification

## Purpose
TBD - created by archiving change m1-node-runtime-core. Update Purpose after archive.
## Requirements
### Requirement: 节点运行时核心生命周期骨架
运行时 MUST 默认关闭 extensions/public/upload，MUST 拒绝零并发/零采样/零停机超时；启动 MUST 创建共享 LoadControl、TrafficScheduler 与周期压力采样；停机 MUST 停止采样、进入 Stopping、暂停调度队列并归还额度、保存检查点并进入 Stopped。

#### Scenario: 默认安全与无效配置
- **WHEN** 读取 RuntimeConfig::default 或传入零并发/零采样/零超时
- **THEN** 三个安全开关为 false；无效配置返回 InvalidSize

#### Scenario: 优雅停机
- **WHEN** 调度队列有未完成应用工作后调用 shutdown
- **THEN** 队列清空并计入 paused_on_shutdown、预算归零、生命期为 Stopped、之后提交返回 Busy

