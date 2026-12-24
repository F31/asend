# M0.4dd m1-console-telemetry 平台/框架/隐私/依赖评估

- 日期：2026-12-22
- 范围：`m1-console-telemetry` 任务 2.1
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 性质：**评估文档，非实现/非真实宿主验收；2.2/2.3/2.4/3.1 仍 NOT_RUN。**

## 产出

- `openspec/changes/m1-console-telemetry/platform-review.md`：
  - 方案对比：本地只读 CLI/JSON（首选，无新增依赖/无网络端口）、桌面只读面板（后置，跟随桌面评估）、远端 Console/集中遥测（默认禁止）。
  - 边界：只读、无远控/默认上传、不引入监控 SDK/外置协调；字段建议（设备/构建/策略版本/账号代次/公告修订/服务状态/脱敏轨迹）与隐私脱敏、保留/清理/导出授权。
  - 平台：本地文件权限、跨端分别记录、未知不回退；核心缺口为统一只读诊断快照/分页/导出/版本模型。
- 任务勾选：`m1-console-telemetry` 2.1；任务进度 3/7。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `openspec validate --all --strict --no-interactive` | 0 | 119 passed, 0 failed |

## 未测项/限制

- 未实现只读入口/导出、字段模型、脱敏过滤、保留清理与访问控制；未验证桌面/移动真实宿主/服务状态证据。
- 未执行 2.3 负向测试、2.4 真实宿主/移动证据、3.1 联合验收；评估不构成阶段通过。

## 回退

- 删除 `openspec/changes/m1-console-telemetry/platform-review.md`，还原 `tasks.md` 2.1 未勾选与 `WORK.md` 该卡记录，删除本证据。
