# M0.4di m1-channel-distribution 2.1 设计评审与依赖/许可证/平台影响评估

- 日期：2026-12-22
- 范围：`m1-channel-distribution` 任务 2.1
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 性质：**阶段设计评估；前置节点运行时/托管阶段验收未通过，2.2/2.3/2.4/3.1 保持 NOT_RUN。**

## 产出

- `openspec/changes/m1-channel-distribution/design-review.md`：
  - 边界与门禁：消息落账、前后台切换、慢端隔离、游标补齐；普通聊天不按人复制正文/不以已读代替送达；不引入外部 MQ/缓存。
  - 可复用核心与缺口（频道序列/保留/订阅水位/游标范围与权限 revision/慢端限流/前后台提示）。
  - 设计建议：单事务序列与操作去重、缺口区间补齐、带水位快照+游标、event_id 去重与视图/游标同事务、慢订阅 256项/1MiB 可恢复游标、推送仅唤醒、权限变化丢弃旧范围、K05 连接背压与过载顺序。
  - 依赖/许可（无需新增 crate/消息队列）、平台/隐私/审计边界、2.2 前置与 ND05/44/48/附件25证据门槛。
- 任务勾选：`m1-channel-distribution` 2.1；任务进度 3/7（实施任务保持未开始）。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `openspec validate --all --strict --no-interactive` | 0 | 121 passed, 0 failed |

## 未测项/限制

- 未实现频道日志/游标/订阅/慢端隔离/权限失效/前后台恢复；未验证 SQLite 大群容量/慢端/重连风暴/断电/移动后台。
- 未执行 ND05/ND44/ND48 与附件25真实证据；前置阶段验收未通过（NOT_RUN）；3.1 联合验收未开始。评估不构成阶段通过。

## 回退

- 删除 `openspec/changes/m1-channel-distribution/design-review.md`，还原 `tasks.md` 2.1 未勾选与 `WORK.md` 该卡记录，删除本证据。
