# m0-3-transfer-recovery Specification

## Purpose
TBD - created by archiving change m0-3-transfer-recovery. Update Purpose after archive.
## Requirements
### Requirement: DATA 断开暂停与 RESUME 续传
DATA 通道在 DATA_END 前断开 MUST 使接收端转 PAUSED 并保留检查点；同时接受控制面 STATUS（返回 PAUSED/当前 epoch）、CANCEL（终态守卫）与 RESUME；过时 epoch RESUME MUST 回 STATE 且原因 STALE_EPOCH；合法 RESUME MUST 返回 ResumeState 区间列表与末尾零标记、递增代次、签发新票据并通过 Accept 回送，发送端只补缺失区间后完成 DataReady/Commit/SAVED。

#### Scenario: 首块后断连再续传
- **WHEN** 发送端发送首块后关闭 D 连接，查询 STATUS，发送过时 RESUME，再执行合法 RESUME
- **THEN** 状态依次 PAUSED、STALE_EPOCH、新代次续传；最终 SAVED 且文件与源一致

### Requirement: 状态查询与终态保护
STATUS 在 SAVED 后 MUST 回原 Saved 四字段；SAVED 后收到 CANCEL/RESUME MUST 保持 SAVED 并回原 Saved；LIST 时 REJECT MUST 转 REJECTED 且拒绝 ACCEPT；WRITING 可暂停或取消，CANCELLED 后 MUST 拒绝 COMMIT。

#### Scenario: 终态不回退
- **WHEN** SAVED 后发送 CANCEL 或已取消后尝试提交
- **THEN** 前者仍回 Saved，后者 INVALID_STATE

