# OpenSpec 任务对账与归档

- 日期：2026-12-22
- 范围：OpenSpec 治理（任务对账、基线规格生成、归档 10 个已完成本地变更、建立余项待办变更）；无代码变更
- 工作目录：`/mnt/e/projects/asend`（Git，分支 `main`，提交 `ced306f`）
- 输入：10 个 M0 变更任务清单及既有 evidence 记录

## 变更

- 任务对账：
  - `m0-1-proof-loop`：8.1/8.2/8.3 标为完成并注明由 M0.2/M0.3/M0.4 变更实施及证据路径；8.4～8.6 保持未完成。
  - `m0-3-files-core`：4.1 标为完成（m0-3-files-wire）；4.2/4.3 保留。
  - `m0-3-files-wire`：3.1 标为完成（m0-3-transfer-control/recovery）；3.2/3.3 保留。
  - `m0-3-transfer-control`：2.1 标为完成（m0-3-transfer-recovery）；2.2～2.4 保留（仅部分完成）。
  - `m0-4-load-exit-core`：3.1 标为完成（C/M 由 scheduler/pressure-driver；D/周期采样转余项）；3.2/3.3 保留。
  - `m0-4-load-wiring`：2.1 标为完成（m0-4-scheduler）；2.2/2.3 保留。
  - 未验证的双机/断电/Windows/NFC/K06/独立实现/正式基准保持未勾选，不提前完成。
- 新增活跃变更 `openspec/changes/m0-residual-backlog/`（proposal/design/spec/tasks，0/17）汇总：
  - 调度与双工循环余项 1.1～1.5
  - 文件/发现/群组余项 2.1～2.5
  - 验收与正式基准 3.1～3.5（均 NOT_RUN）
  - V0.10.1 后续里程碑 4.1～4.2
- 归档 10 个变更至 `openspec/changes/archive/2026-12-22-*/`，规格合并至 `openspec/specs/`（15 个能力规格，共 34 条需求）。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `openspec validate --changes --strict --no-interactive`（归档前） | 0 | 10 passed |
| `openspec validate m0-residual-backlog --strict --no-interactive` | 0 | valid |
| `openspec archive <change> -y` ×10 | 0 | 10 个归档成功；未完成任务仅警告并保留至归档/余项变更 |
| `openspec list` | 0 | 活跃变更仅 `m0-residual-backlog`（0/17） |
| `openspec list --specs` | 0 | 15 个基线规格 |
| `openspec validate --all --strict --no-interactive` | 0 | 16 passed, 0 failed |

## 未改变与未测

- 未修改任何 Rust 代码、Cargo 依赖、契约、样例或 reference；本次未重跑 Cargo 验证（上卡结果仍为 60 测试通过）。
- 双机/真实断电/Windows/NFC/K06/独立实现/正式基准仍未执行，继续 NOT_RUN。
- 回退：从 git 恢复 `openspec/`、`WORK.md` 并删除本证据文件。
