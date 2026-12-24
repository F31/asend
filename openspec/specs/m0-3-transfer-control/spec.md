# m0-3-transfer-control Specification

## Purpose
TBD - created by archiving change m0-3-transfer-control. Update Purpose after archive.
## Requirements
### Requirement: 文件控制面到数据面端到端
发送方 MUST 在业务 asend/1 发送 Offer、Manifest 分页，接收方 MUST 严格校验并回 Accept（epoch/ticket）；发送方 MUST 在 asend-data/1 以 OPEN 首帧消费票据、按块长发送 BLOCK 与 DATA_END；接收方 MUST 完成屏障后发 DataReady；发送方 MUST 发 Commit 并校验 Saved 四字段；接收方 MUST 复算最终摘要、原子发布后才回 Saved。

#### Scenario: 10,000 字节文件端到端
- **WHEN** 双方以 file_v1/route_epoch 完成 AGREE 并执行上述流程
- **THEN** 接收状态 SAVED，输出文件与源一致，双方 CommitEcho 相等

### Requirement: 控制面残留明确
RESUME/RESUME_STATE/STATUS/CANCEL/REJECT/STATE 控制面条目与超时/断开自动迁移 MUST 在后续卡完成，当前不得宣称已具备完整恢复控制面。

#### Scenario: 未实现项记录
- **WHEN** 查阅证据与任务清单
- **THEN** 上述条目明确标 NOT_RUN

