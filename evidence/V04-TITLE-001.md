# V04 群聊本地群名称真实持久化与群管理编辑闭环

2026-12-26，任务 **V04-TITLE-01**（承接 V04-LIVE-001/002 残余：真实群聊无标题字段，UI 始终回退短标识 `群组 cccccccc`）。基线 `ffc26a9`；保留既有未提交改动与历史 `evidence/UI-01/`、`evidence/V04-LIVE-001/`、`evidence/V04-LIVE-002/` 不改写。本轮有产品/前端/测试改动；未提交、未推送、未切换分支。

## 1. 目标与边界

参考 D05 将“群组资料（头像、名称、简介、编号、限时邀请）”列为后续能力；当前固定群协议没有群名称字段。本轮只实现**本机显示的本地群名称**，不伪造远端已验证群资料、不修改协议、不改 SQLite schema：

- 默认未设置时继续显示短标识 `群组 <前8位>`，不虚构群名。
- 设置的名称只保存在本机 `desktop-group-titles.json`，所有投影均保持 `name_trusted=false`，UI 明确标注“本机名称 · 未验证 / 不会同步到其他成员”。
- 群组托管等仍保持 disabled / 未实现。

## 2. 红灯（先写失败测试）

1. 新增真实端到端脚本 `crates/asend-desktop/tests/v04_live_group_title.mjs`：
   - 真实 CLI `group-save` 写群成员；真实双 `asend-desktop serve`、真实 invite/trust/运行时；A 真实 `POST /api/v1/group/send` 让 B 创建真实 `kind=group` 会话；真实 Chrome 打开 B 群聊。
   - 修复前退出 **1**（`evidence/V04-TITLE-001/red-live-group-title.log`），已通过前 8 项（真实群发送、无标题 `title=null/name_trusted=false` 诚实、UI 短标识回退），失败于 `group_manage_offers_local_title_entry`：群管理无群名称入口。
2. 扩展 `tests/v04_lib.mjs` 与 `tests/v04_info.mjs` 行为夹具（GET detail 投影 `conversation` 标题、`PUT /api/v1/conversations/{id}/title` 成功/失败/冲突/参数校验）：
   - 修复前退出 **1**（`evidence/V04-TITLE-001/red-v04-behavior.log`），失败于 `group_manage_has_local_title_entry`。

## 3. 实现内容

- **核心持久化与校验**：
  - 新增 `crates/asend-core/src/app/group_titles.rs`：
    - `desktop-group-titles.json` 经既有 `PersistentJson`（`format_version=1`、临时文件+fsync+原子替换、修订检查）保存储标题与操作记录：`{api_version:1, titles:{conversation_id:title}, operations:{operation_id:{kind:"title", conversation_id, title, result_ms}}}`。
    - 严格校验文档字段/十六进制会话 ID/标题/操作键；损坏文件返回 `CORRUPT_GROUP_TITLES` 且不覆盖。
    - `group_titles()` 读取本地群名称映射；`set_group_title(operation_id, conversation_id, title)` 校验 operation_id、非零会话、标题 trim 后 1..=64 字符且无控制字符、真实会话存在且 `kind=="group"`；同 operation_id 同请求幂等重放、异请求 409 `OPERATION_CONFLICT`；响应 `kind:"title"` 且 `name_trusted:false`。
  - `crates/asend-core/src/app/mod.rs` 新增 `group_titles_lock`、模块与导出；无 SQLite schema/迁移。
- **桌面 API 与投影**：
  - 新增 `PUT /api/v1/conversations/{id}/title`，严格 `deny_unknown_fields` 请求体 `{operation_id, title}`；路径校验、写入前 `recheck_write_permission`（令牌/Origin/数据目录写权限）；错误码 `INVALID_GROUP_TITLE`（参数/非群会话）、`CONVERSATION_NOT_FOUND`、`OPERATION_CONFLICT`、`CORRUPT_GROUP_TITLES`。
  - `inbox_json` 与 `conversation_detail_json` 读取真实 `group_titles()`：仅对 `kind=group` 投影真实本地标题；`title=null` 仍表示未设置；`name_trusted=false` 始终不提升为可信远端名称。
  - 群详情 capabilities 新增 `group_title: true`（仅群会话）；直聊保持 `false`，直聊写入返回 400。
- **前端群管理编辑入口**：
  - `assets/app.js`：`loadConversationDetail` 从详情 `conversation` 同步 `title`/`name_trusted`；`updateConversationTitle` 同步当前线程、缓存与收件箱列表并重绘线程。
  - 群管理新增 `manage-title`“群名称”入口：未设置显示“未设置 · 当前使用短标识”，已设置显示“本机名称 · 未验证 · <title>”；点击打开原生复用弹窗“群名称”，输入 `group-title-input`（maxlength 64）、`group-title-save`/`group-title-cancel`/`group-title-status`，明确说明“仅保存本机显示的群名称（未验证），不代表已验证的远端群资料，也不会同步到其他成员”。
  - 保存调用真实 `PUT /api/v1/conversations/{id}/title`；成功更新线程/收件箱/弹窗状态“已保存本机群名称（未验证）”；失败显示“保存失败：…”并保留输入与旧标题；取消不提交、不改名；沿用 V01 弹窗焦点/关闭语义。
  - `assets/style.css` 增加群名称编辑器样式；`renderGroupInfo` 群管理可用条件纳入 `group_title`，不改变既有成员/公告/托管能力语义。
- **测试**：
  - 新增 `crates/asend-desktop/tests/group_title.rs`：真实桌面服务 HTTP 闭环，覆盖无令牌 401、无 Origin 403、保存/重放/操作冲突、空/超长/控制字符/未知会话/直聊拒绝、收件箱与详情投影、`name_trusted=false`、`group_title` capability、快照消息/投递/回执证据计数不变、持久化文件内容、损坏文件拒绝且不覆盖。
  - `tests/v04_info.mjs` 新增 9 项群名称行为检查（入口、编辑器本地未验证说明、失败保留、成功更新、真实端点载荷、收件箱更新、重新进入入口反映标题、取消不改名、管理入口文本）；行为总数 32→41。
  - `v04_live_group.mjs`/`v04_live_member_states.mjs` 支持 `V04_OUT_DIR` 隔离输出，避免改写历史证据。

## 4. 验证结果与证据

- 红灯：`red-live-group-title.log`（退出 1，失败于无 `manage-title` 入口）；`red-v04-behavior.log`（退出 1，失败于无 `manage-title` 入口）。
- 真实端到端：`node crates/asend-desktop/tests/v04_live_group_title.mjs` 退出 **0**，**34/34** 通过（`evidence/V04-TITLE-001/live-group-title.log`）：
  - 真实群发送 `delivered=1/failed=0/offline=0`；B 创建真实 `kind=group` 会话；初始 inbox/detail `title=null/name_trusted=false`；Chrome 真实显示短标识 `群组 cccccccc`。
  - Chrome 打开真实群聊 → 群管理 → 群名称编辑器（初始为空、maxlength 64、说明仅本机未验证不同步）→ 输入“山野真实群组”保存 → 真实 `PUT /api/v1/conversations/{id}/title` 200。
  - UI 线程标题与收件箱行更新为“山野真实群组”，弹窗/入口明确显示“本机群名称（未验证）”；API inbox/detail 投影标题且 `name_trusted=false`，detail `capabilities.group_title=true`；磁盘 `desktop-group-titles.json` `format_version=1` 且 `titles[groupId]="山野真实群组"`。
  - Chrome reload 后标题持久化；API `PUT` 真实保存“API 群名称”，同操作重放幂等 200，同 operation_id 异文 409 `OPERATION_CONFLICT`；空白/65 字符标题 400 `INVALID_GROUP_TITLE`；未知会话 404 `CONVERSATION_NOT_FOUND`；直聊 400 `INVALID_GROUP_TITLE`；无令牌 401、无 Origin 403；失败写入后保留最后已保存标题 `API 群名称`；群名称写入前后消息/投递/回执证据计数一致。
  - 三张 1440×900 截图：`group-title-unset-1440.png`、`group-title-editor-1440.png`、`group-title-saved-1440.png`。
- 行为测试：`node crates/asend-desktop/tests/v04_info.mjs` 退出 **0**，**41/41**（`evidence/V04-TITLE-001/v04-behavior.log`），含失败保留输入/旧标题、真实 PUT 载荷、成功更新、取消不改名。
- Rust 测试：`cargo test -p asend-desktop --test group_title --locked --offline` 退出 **0**，**1 passed**（`evidence/V04-TITLE-001/group-title-test.log`）。
- `cargo fmt --all -- --check` 退出 **0**；`git diff --check` 退出 **0**。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 退出 **0**（`evidence/V04-TITLE-001/clippy.log`）。
- `./scripts/ci-check.sh` 退出 **0**：**81 个测试结果合计 308 passed、0 failed**，`openspec validate --all --strict` **127 passed**（`evidence/V04-TITLE-001/ci-check.log`、`ci-check.exit`）。
- 前端回归退出 **0**：`frontend_contract.mjs`；V01 49/49、V02 41/41、V03 18/18、V04 41/41、V05 55/55、V06 47/47；`v04_visual_metrics.mjs` 退出 0（`frontend-*.log`）。
- 既有真实 V04 回归（通过 `V04_OUT_DIR=/tmp/opencode/...` 隔离输出，未改写历史证据）：`v04_live_group.mjs` **23/23**、`v04_live_member_states.mjs` **23/23**、`v04_live_server.mjs` 退出 0（`regression-live-*.log`）。

## 5. 未测项（NOT_RUN）

- 本轮是**本机本地群名称**：不同步到其他成员/设备，不做协议群资料（头像/简介/编号/限时邀请），不声称已核验远端名称；多设备一致性未做。
- 不支持清空本地群名称（空白标题按 `INVALID_GROUP_TITLE` 拒绝；只能替换为其他 1..=64 字符名称）；暂无 CLI `group-save/show` 的群名称编辑/输出（本轮通过桌面 API/UI 与核心 `AppService` 管理，CLI 成员命令保持原状）。
- 群组托管仍 disabled/NOT_RUN。
- 真实跨机/弱网/断电/真实双机、Tauri/系统 WebView、屏幕阅读器/IME/物理高 DPI、macOS/移动真机、发布签名仍 `NOT_RUN`。

## 6. 回退方式

还原产品/测试 hunk：删除 `crates/asend-core/src/app/group_titles.rs`；还原 `crates/asend-core/src/app/mod.rs`、`crates/asend-desktop/src/{config.rs,requests.rs,projections.rs,messages_api.rs,routes.rs}`、`crates/asend-desktop/assets/{app.js,style.css}`、`crates/asend-desktop/tests/{v04_lib.mjs,v04_info.mjs,v04_live_group.mjs,v04_live_member_states.mjs}`；删除新增 `crates/asend-desktop/tests/group_title.rs`、`v04_live_group_title.mjs`、`evidence/V04-TITLE-001/`、`evidence/V04-TITLE-001.md` 与 `WORK.md` 本轮记录。无 SQLite schema/迁移；已有 `desktop-group-titles.json` 可由用户自行保留或删除，不影响消息/投递/文件/绑定数据。

## 7. 下一步

群聊本地群名称的真实持久化、API、群管理编辑与浏览器验收闭环并停止。剩余为群组托管等产品接口缺口，以及真实平台/宿主/双机/断电/签名等环境项；是否按明确范围提交/推送既有未提交改动仍待确认。不自动提交、不推送。
