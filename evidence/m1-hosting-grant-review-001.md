# M0.4dh m1-hosting-grant 2.1 设计评审与依赖/许可证/平台影响评估

- 日期：2026-12-22
- 范围：`m1-hosting-grant` 任务 2.1
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 性质：**阶段设计评估；前置 `m1-node-runtime` 3.1 验收未通过，2.2/2.3/2.4/3.1 保持 NOT_RUN。**

## 产出

- `openspec/changes/m1-hosting-grant/design-review.md`：
  - 阶段边界与门禁（能力分开显示、设备+群双层授权交集、单写迁移、撤权停新任务、缺核权路径显式报缺、旧主隔离前禁止接管、健康需证据）。
  - 可复用核心（storage/load/scheduler/pairing/group/node/identity）与缺口（grant 记录/代次、双层授权求交、单写租约、配额/保留/健康模型、缺条件API）。
  - 设计决策建议：grant 字段/revision/代次、双层交集、单写租约与迁移隔离、撤权停发/停写/清理、资源与健康未知、默认不公网/不上传、不引入外部协调组件。
  - 依赖/许可（现有 workspace 无需新增 crate；109 包许可可识别）、平台/隐私/审计边界、2.2 前置与 ND/附件25证据门槛。
- 任务勾选：`m1-hosting-grant` 2.1；任务进度 3/7（实施任务保持未开始）。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `openspec validate --all --strict --no-interactive` | 0 | 121 passed, 0 failed |

## 未测项/限制

- 未实现 grant/hosting 模型、双层授权、单写迁移、撤权接口、配额/健康证据；前置节点运行时验收未通过（2.4b/3.1 NOT_RUN）。
- 未执行 ND06/07/08/12/13/14/39/42/45/46/47 与附件25真实证据；未验证跨平台配额/断电/时钟回拨/Windows；3.1 联合验收未开始。评估不构成阶段通过。

## 回退

- 删除 `openspec/changes/m1-hosting-grant/design-review.md`，还原 `tasks.md` 2.1 未勾选与 `WORK.md` 该卡记录，删除本证据。
