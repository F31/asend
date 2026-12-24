# M0.4ea 桌面助手草稿/引用/失权隐藏只读投影（D2.6）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D2.6
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅本地草稿读投影与引用失效隐藏；不生成、不确认、不转公告、不清理、不接真实模型。**

## 接口与规则

- `GET /api/v1/assistant`（令牌）：读取 `<data-dir>/desktop-assistant.json`：
  - 严格校验顶层仅 `drafts[]`、最多 100 条；每条 draft 仅含 `draft_id/kind/audience/claims/status/updated_ms`；`kind` 限 `summary|announcement`、`status` 限 `draft|confirmed`；claims 1..50 条，每条仅含 `text/citations`；citations 非空，每项含 `source_notice_id`（合法公告 ID）、`version>=1`、`locator`（`chars:` 前缀且 ≤128 字节）；声明文本按公告正文约束校验。
  - 对每条草稿的全部引用检查 `desktop-notices.json` 中对应公告是否存在且当前 `version` 等于引用 `version`：全部匹配才返回原草稿；任一不匹配则计入 `hidden_drafts`，且不返回该草稿任何内容。
  - 返回 `provider=null`、`provider_state="not_configured"`、`capabilities{generate,confirm,publish_notice,cleanup}=false`、`source_rule` 说明。
  - 缺失文件返回空草稿；损坏/字段非法返回 500 `CORRUPT_ASSISTANT`；公告文件损坏经 `CORRUPT_NOTICES` 返回 500；未认证返回 401。
- 前端新增“本机助手草稿”面板：显示可见草稿的声明与公告版本引用、状态、隐藏数量及生成/确认/转公告未接入提示；读取失败显示错误；刷新同步重载。
- 测试扩展：未认证 401、引用匹配时草稿可见、公告更正到新版本后旧引用草稿隐藏且不返回旧内容、永久失效引用计数、能力全 false、静态资源断言。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 178 通过（测试扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- D3.7 生成草稿、引用再核权确认、转为公告、临时结果清理均未实现（`capabilities` 全 false）；未接入真实模型或核心 `assist` 适配层；`desktop-assistant.json` 目前仅由后续动作/外部写入，桌面端没有创建入口。
- 草稿/声明/引用由外部文件提供，虽然严格校验格式与引用版本，但未在写入侧强制来源勾选/失权策略；草稿正文在本地明文文件。
- 仅按公告版本判断引用有效；公告被移除/删除时文件校验可能先报损坏；未支持其他来源类型（消息/文件/剪贴板）。
- 未真实浏览器端到端、CSP/可访问性、双机/平台验收；其余桌面动作/运行时接入与全部真实验收仍 NOT_RUN。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D2.6 与 `WORK.md`；删除本证据。
