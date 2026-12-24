# m0-4-manifest-budget Specification

## Purpose
TBD - created by archiving change m0-4-manifest-budget. Update Purpose after archive.
## Requirements
### Requirement: 清单处理全局预算
with_load 接收端 MUST 在解析每页 MANIFEST 时预留全局 manifest 字节预算；超额 MUST 发送 REJECT(MANIFEST_BUDGET) 并返回 Load(ManifestBudgetExceeded) 且不落库；成功接收后预算 MUST 归零。

#### Scenario: 预算被占用后拒绝
- **WHEN** 共享 LoadControl 已预留 2 MiB manifest 预算，接收端解析 MANIFEST 页
- **THEN** 发送方收到 Reject(MANIFEST_BUDGET)，接收返回 ManifestBudgetExceeded，任务 Unknown

