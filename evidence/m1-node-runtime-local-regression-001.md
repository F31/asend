# M0.4cu m1-node-runtime 本机自动化回归证据与任务拆分

- 日期：2026-12-22
- 范围：`m1-node-runtime` 任务 2.2 拆分与 2.4a 本机回归证据
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无源码改动
- 边界：**本机自动化结果不等于真实双机/断电/Windows/NFC/K06/独立实现/M0 验收；ND01/ND02/ND41 均 NOT_RUN。**

## 任务拆分

- `2.2a` 无头节点最小链路：已由 16 张 M1 切片完成（骨架、身份、信任/撤销、监听/接受、Ping、Envelope 收/发/回执/拒绝/去重、等级1/2/3、重试、停机排空）。
- `2.2b` 阶段剩余主体（未勾选）：配对码流程、文件/群组业务命令、桌面共用接口、真实双机互传。
- `2.4a` 本机自动化回归证据（已勾选）；`2.4b` ND01/ND02/ND41 与真实 r2 全套回归证据（未勾选，NOT_RUN）。

## 本机回归结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 162 通过（0 失败/0 忽略） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 114 passed, 0 failed |

## ND/真实环境 NOT_RUN 记录（原始分母保留）

| 用例 | 状态 | 原因 | 通过/失败/超时 |
|---|---|---|---|
| ND01 局域网双机无外网 | NOT_RUN | 无真实双机环境 | 0/0/0 |
| ND02 会后启用内嵌网页 | NOT_RUN | 扩展默认关闭且未实现内嵌网页 | 0/0/0 |
| ND41 r2旧端无X101 | NOT_RUN | 无独立旧 r2 实现/抓包环境 | 0/0/0 |
| 既有 r2 真实全套回归 | NOT_RUN | 仅本机自动化测试，未在真实双机/平台执行 | 0/0/0 |
| 断电/Windows/NFC/K06/M0复核 | NOT_RUN | 平台/故障环境缺失 | 0/0/0 |

## 未测项/限制

- 162 个测试为本机回环/进程内结果，不冒充双机、真实断电、Windows 实机、独立实现互通或 M0 复核。
- 2.2b、2.4b、3.1 仍未完成，阶段未验收通过。

## 回退

- 还原 `openspec/changes/m1-node-runtime/tasks.md` 原 2.2/2.4 条目与 `WORK.md` 该卡记录，删除本证据。
