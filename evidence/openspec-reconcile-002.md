# OpenSpec 阶段 0 对账与归档（2026-12-22）

- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 范围：旧活跃变更勾选对账、余项移入 backlog、已完成变更归档
- 未执行项：未提交代码/变更；未归档含未完成任务的 5 个活跃变更。

## 对账

- `m0-4-group-scheduled`：`3.2` 拆为 `3.2a`（多任务公平/双工/采样，已完成）与 `3.2b`（并发群分发，移入 backlog `2.6`）；`3.1` 指向 backlog `1.6d`，`3.3` 指向 backlog `3.1～3.4`。
- `m0-4-transfer-scheduled`：`3.2` 拆为 `3.2a`（隔离/公平/双工/采样，已完成）与 `3.2b`（完整多任务公平/在途超时取消，移入 backlog `1.3b4`）；`2.3` 移入 backlog `2.7`；`3.1` 指向 `1.6d`；`3.3` 指向 `3.1～3.4`。
- `m0-4-data-driver`：`3.2` 拆为 `3.2a`（D 端点轮转/双工/排队回收，已完成）与 `3.2b`（在途超时取消，指向 `1.3b4`）；`3.1` 指向 `1.6d`；`3.3` 指向 `3.1～3.4`。
- `m0-4-bench-harness`：`2.2b` 双机项指向 backlog `3.1`。
- `m0-residual-backlog` 新增：`1.3b4` 在途超时取消/完整公平、`2.6` 并发群分发、`2.7` scheduled 恢复专项测试。

## 归档

将 37 个标记 Complete 的 change 归档至 `openspec/changes/archive/`，活跃变更余下：
- `m0-residual-backlog`
- `m0-4-bench-harness`
- `m0-4-group-scheduled`
- `m0-4-transfer-scheduled`
- `m0-4-data-driver`

## 验证

- `openspec validate --all --strict --no-interactive`：57 passed, 0 failed。
- `openspec list`：仅 5 个活跃变更（4 个含后续跟踪项 + backlog）。
- 无代码变更；沿用 105 测试通过。
