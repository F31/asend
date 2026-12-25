# arch-governance-plan-001

2026-12-25，仓库 HEAD `d597267`，工作目录 `/mnt/e/projects/asend`。任务：按 R67 架构审查建议与无向前兼容约束，编制后续 OpenSpec 规格与任务规划。未修改产品源码、现有测试或参考契约。

## 输入

- `evidence/ARCH-R67-01-review.md`
- `evidence/ARCH-R67-01.md`
- `asend_OpenCode开发指南.md`、`WORK.md`
- `reference/v0.10.1/docs/asend_D03_通信内核与平台适配技术规格_V0.10.1.md` K01/K01.2/K01.3/K05
- 现有 `openspec/changes/*` 规格格式与 `openspec` CLI

## 执行

- 核对现有变更、规格目录、任务书写法和 `openspec` 版本（1.3.1）。
- 新建 `openspec/changes/arch-governance/`：
  - `.openspec.yaml`
  - `README.md`
  - `proposal.md`
  - `design.md`
  - `specs/arch-governance/spec.md`
  - `tasks.md`
- 规格包含 10 项需求与场景：无向前兼容版本化状态、数据目录单写与原子持久化、绑定仓储与可靠退出、统一操作状态机、SQLite 单写/读写分离/分页、节点统一预算/监听/调度、适配层薄与共享应用语义、端口适配器依赖倒置、纯协议与可裁剪构建、任务执行纪律与证据。
- 任务按 ARC-01～ARC-13 分三阶段编排，全部保持未勾选；包含删除旧迁移、直发 API、包装器、重复 JSON 持久化与死代码的明确子任务。

## 验证

命令与退出码：

- `openspec validate --all --strict`：退出 0，`Totals: 127 passed, 0 failed (127 items)`，其中 `change/arch-governance` 通过。
- `openspec show arch-governance --json`：退出 0，列出 10 个 ADDED 需求增量（工具提示 `--json` 的 `scenarios` 标志不适用）。

未运行：Rust 构建/测试（本次仅文档与规格规划，无源码变更）。

## 后续与回退

- 下一步：按任务顺序从 ARC-01 开始，先写失败行为测试。
- 回退：删除 `openspec/changes/arch-governance/`、本证据文件，并撤销 `WORK.md` 追加行。
- NOT_RUN：实现与验收均未执行；双机、断电、平台与性能证据继续按各任务记录 NOT_RUN。
