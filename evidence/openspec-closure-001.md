# M0.4cr OpenSpec 规格任务闭环整理

- 日期：2026-12-22
- 范围：OpenSpec 变更任务闭环与归档整理
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅整理任务状态与归档已完成规格；未运行真实双机/断电/Windows/系统mDNS；这些仍 NOT_RUN。**

## 变更

- 核对并更新四份旧 M0 活跃变更的跨卡后续项，均注明由何卡完成或由 backlog 持续跟踪：
  - `m0-4-data-driver`：3.1 由 m0-4-callers-scheduled/1.6d2；3.2b 由 m0-4-inflight-cancel/1.3b4；3.3 NOT_RUN 由 backlog 3.1～3.4 跟踪。
  - `m0-4-transfer-scheduled`：2.3 由 m0-4-scheduled-resume/2.7；3.1 由 1.6d2；3.2b 由 1.3b4；3.3 NOT_RUN 由 backlog 跟踪。
  - `m0-4-group-scheduled`：3.1 由 1.6d1/1.6d2；3.2b 由 m0-4-group-concurrent/2.6；3.3 NOT_RUN 由 backlog 跟踪。
  - `m0-4-bench-harness`：2.2b NOT_RUN 由 backlog 3.1 跟踪。
- 使用 `openspec archive <name> -y` 归档 51 个任务全部勾选的已完成变更（含近期 M1 切片），并同步主 specs；无源码改动。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `openspec validate --all --strict --no-interactive` | 0 | 114 passed, 0 failed |
| `cargo test --workspace --locked` | 0 | 160 passed |

## 仍活跃/未闭环（11 个）

- `m0-residual-backlog` 75/81：余 6 项均为阻塞 NOT_RUN（Windows 实机、系统 mDNS/真实5353、双机、断电、Windows/NFC/K06、独立实现/M0复核）。
- `m1-node-runtime` 2/7：主体网络流程/桌面/双机等未完成。
- 9 个 M1 规划变更各 2/7：`m1-hosting-grant`、`m1-channel-distribution`、`m1-content-components`、`m1-governance-replica`、`m1-capacity-drills`、`m1-desktop-prototype`、`m1-mobile-background`、`m1-console-telemetry`、`m1-ai-assist`，仅立项完成，主体与验收未开始。

## 回退

- 从 `openspec/changes/archive/` 取回本次归档的 51 个变更目录并还原四份 tasks.md；主 specs 可删除本次新增能力规格并重新校验。
