# fault-recovery-acceptance Specification

## Purpose
TBD - created by archiving change m0-1-proof-loop. Update Purpose after archive.
## Requirements
### Requirement: 崩溃边界与恢复验收
A06 MUST 在两个进程先演练：提交前终止接收端不得报告成功；提交后丢掉首份回执、重启接收端、以原 ID 和原端点重投，收件行仍为一且发送端获得可核验结果；MUST 补测过期、撤权、迟到回执与错误端点。

#### Scenario: 提交前终止
- **WHEN** 接收端在持久化提交前被强制终止
- **THEN** 发送端得不到成功回执，恢复后无该消息收件行

#### Scenario: 提交后丢回执并重启
- **WHEN** 接收端提交成功后丢弃首份回执并被重启，发送端用原 ID 与原端点恢复
- **THEN** 接收端查询到唯一收件记录，发送端获得与原目标匹配的核验结果，不产生第二条记录

#### Scenario: 过期、撤权、迟到与错误端点
- **WHEN** 投递已过期、授权被撤销、回执迟到或端点不符
- **THEN** 不再新增提交，迟到回执不推进状态，错误端点不改变原投递

### Requirement: 证据分账与脱敏
每次执行 MUST 在 `evidence/` 新建独立运行记录并更新 `WORK.md`，记录工具链、输入修订、变更文件、原始命令与退出码、未测项、回退方式和下一步；日志与证据 MUST NOT 记录私钥、口令、完整消息或剪贴板内容；回环、双进程、双机、独立实现 MUST 分开统计，未执行 MUST 写 NOT_RUN，环境错误 MUST NOT 写成产品失败。

#### Scenario: 无双机环境
- **WHEN** 执行 A06 时没有第二台真实电脑
- **THEN** 双进程结果单独记录，双机验收标 NOT_RUN，报告不得把回环写成双机通过

#### Scenario: 进程崩溃不等于断电耐久
- **WHEN** 仅执行进程强制终止测试
- **THEN** 证据说明只验证进程崩溃恢复，不宣称已验证真实断电耐久与存储控制器行为

