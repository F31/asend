# A00 工程盘点与本机复验

- 日期：2026-12-22
- 范围：A00（工程盘点、隔离环境静态复验、证据登记）；未进入 A01 实现
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库，`git rev-parse` 退出，无提交号）

## 环境与现状

- 工具链：CPython 3.12.3、rustc 1.96.0、cargo 1.96.0、openspec 1.3.1、libprotoc 35.1
- 依赖（隔离 `.venv`，按 `reference/v0.10.1/contracts/requirements.txt` 安装）：
  grpcio-tools 1.86.1、grpcio 1.86.1、protobuf 7.37.1、jsonschema 4.26.0、referencing 0.37.0、attrs 26.1.0、jsonschema-specifications 2025.9.1、rpds-py 2026.6.3、typing-extensions 4.16.0
- 现有内容：`reference/v0.10.1` 只读评审包、`docs/` 各版评审材料与 UI 样例、`reference/ui`、`AGENTS.md`、`WORK.md`、`asend_OpenCode开发指南.md`、`project-engineering-file.md`、`evidence/linux-static.json`、`openspec/`。
- 缺口：无 Cargo workspace、无 `asend-core/asend-cli/asend-bench/asend-desktop` 代码、无测试、无产品可执行文件。
- 本地差异：参考锁定 CPython 3.12.16，本机 3.12.3（同主版本，严格模式告警）；Linux/WSL 环境，非 M0 首个目标 Windows x64；无第二台机器。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `.venv/bin/python -B reference/v0.10.1/verify.py --doctor` | 0 | `PASS_WITH_WARNINGS`，checks NOT_RUN，warnings `reference Python 3.12.16` |
| `.venv/bin/python -B reference/v0.10.1/verify.py --report evidence/normal-001.json` | 0 | `PASS_WITH_WARNINGS`，integrity PASS，checks PASS（_checks、semantic、model96～101、negative 10 单故障 DETECTED），warning 仅 Python 补丁版本 |
| `.venv/bin/python -B reference/v0.10.1/verify.py --strict --report evidence/strict-001.json` | 2 | `BLOCKED`，checks NOT_RUN，blockers `reference versions required`，integrity PASS |
| `sha256sum -c SHA256SUMS`（在 `reference/v0.10.1` 与 `contracts` 内） | 0 | 两级摘要全部 OK，原件未改动 |

## 判读与未测项

- 契约与静态工具链检查通过（普通模式）；严格复验因 Python 补丁版本差异 BLOCKED，标记为环境差异与严格复验待办，不改原件、不写为产品失败。
- 静态 PASS 仅覆盖契约、模型回放与校验器自检，不覆盖 Rust 构建、协议实现、网络、配对、SQLite、TLS、双进程或双机。
- 全部 437 项测试定义为 DEFINED，产品实机执行 0；严格复验、Windows 本机复验、双机验收均 NOT_RUN。
- 证据：`evidence/normal-001.json`、`evidence/strict-001.json`、`evidence/a00-reverify-001.md`（`evidence/linux-static.json` 为原制作环境结果，未改写）。

## 下一步

- A01：先记录依赖 ADR，再建立最小 Cargo workspace 与 `wire.json` 向量加载测试。
- 回退：A00 仅新增 `.venv/` 与 evidence 文件、更新 `WORK.md`，删除新增文件即可回退；`reference/` 无改动。
