# M0.4ct m1-node-runtime 设计评审与依赖/许可证/平台影响评估

- 日期：2026-12-22
- 范围：`m1-node-runtime` 任务 2.1
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 性质：**阶段内设计自审记录（非外部评审）；真实平台/双机/ND 证据仍 NOT_RUN。**

## 产出

- `openspec/changes/m1-node-runtime/design-review.md`：
  - 范围与默认关闭边界（extensions/public/uploads 不开放入口；不引入外置协调/队列/缓存）。
  - 架构决策（NodeRuntime 委托既有接受流程、identity/bindings/messages 存储、会话去重/拒绝回执、send 等级1/2/3、停机排空）。
  - 依赖/许可证：直接依赖与无新增外部依赖；`cargo metadata --locked` 109 包均有 license 字段；主要 MIT/Apache/ISC/BSD/Zlib/CC0，无强制 GPL；bundled SQLite 与 ring 的体积/编译影响；tokio 最小特性。
  - 平台影响：Unix key 0600/SIGTERM143；Windows 实机/ACL NOT_RUN；仅显式监听不自动公网；存储非原子/断电耐久 NOT_RUN。
  - 安全边界与遗留（配对码、文件/群组、连接上限/指标、桌面、系统 mDNS、双机、ND01/02/41）。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `openspec validate --all --strict --no-interactive` | 0 | 114 passed, 0 failed |

- `m1-node-runtime` 任务推进到 4/7（2.1、2.3 已勾选；2.2/2.4/3.1 未完成；1.x 立项已完成）。

## 未测项/限制

- 未进行外部人工评审；未重跑许可证全文/平台二进制体积测量；未执行真实双机/断电/Windows/NFC/K06/独立实现/M0 复核。
- 设计评审不改变 2.2 主体剩余能力与 2.4/3.1 阻塞状态。

## 回退

- 删除 `openspec/changes/m1-node-runtime/design-review.md`，还原 `tasks.md` 2.1 未勾选与 `WORK.md` 该卡记录，删除本证据。
