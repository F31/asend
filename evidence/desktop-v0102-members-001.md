# M0.4ed 桌面群成员权限变更/生效值/失权重核（D3.5）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D3.5
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**本地群成员权限覆盖模型与生效值投影；不实现真实群协议权限同步/多管理员/组管理动作。**

## 变更

- `crates/asend-core/src/storage.rs`：新增 `MessageStore::list_groups()` 读取 `group_conversations`/`group_members`（按 conversation 排序、成员保持 display_order，含 revoked 标记与 epoch）。
- `crates/asend-desktop/src/main.rs`：
  - `GET /api/v1/members`（令牌）：读取 `messages.db` 群组与 `desktop-members.json` 规则；投影每组 `version`、成员 domain/peer/endpoint/revoked、rule（默认 `inherit/all/null`）与 `effective`：
    - 无规则 → `inherit/no_rule`；
    - 显式规则未过期 → `allow|deny/explicit`；
    - 规则已过期 → `inherit/expired` 且 `expired=true`；
    - 成员已撤销 → `deny/member_revoked`（覆盖任何规则）。
  - `PUT /api/v1/members`（令牌+同源 Origin）：body `{operation_id,conversation_id,member_domain,member_peer,base_version,permission,scope,expires_at_ms}`：
    - `permission` 限 `inherit|allow|deny`；`scope` 限 `all|messages|files`；`expires_at_ms` 为 null 或 ≥1；`inherit` 清除该成员覆盖规则。
    - 写前 `recheck_write_permission`；从 `messages.db` 重核群与成员存在性，撤销成员返回 409 `MEMBER_REVOKED`（失权禁止提交）；群/成员缺失 404 `GROUP_NOT_FOUND`/`MEMBER_NOT_FOUND`。
    - 每组 `base_version` 乐观并发：过期/未来版本 409 `VERSION_CONFLICT`；成功写入版本 +1。
    - `operation_id` 幂等重放；不同请求复用 409 `OPERATION_CONFLICT`；非法输入 400 `INVALID_MEMBER`。
    - 原子写 `desktop-members.json`（临时文件+sync_all+rename）；损坏/字段非法 500 `CORRUPT_MEMBERS`。
  - 前端新增“群成员权限”面板：会话/成员/权限/范围/到期/当前版本表单、成员“选择设置”、群版本/成员生效值/规则显示、保存错误/冲突提示；刷新同步重载。
  - 更新 `docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md` 权限矩阵补充 members GET/PUT 行。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，**179 测试**（新增 desktop 1 个） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 测试覆盖

- 独立 desktop 测试：未认证 401；初始无规则 inherit/no_rule、撤销成员 deny/member_revoked；允许设置/操作键重放；旧 base 冲突 409 VERSION_CONFLICT；操作键复用不同请求 409 OPERATION_CONFLICT；撤销成员提交 409 MEMBER_REVOKED；成员不存在 404；到期规则生效为 inherit/expired；inherit 清除覆盖规则并递增版本；非法 permission 400；持久化文件版本与规则移除；快照 counts 不变；静态资源断言。

## 未测项/限制

- 权限仅本地覆盖模型，未实现群管理员角色/权限继承基值/多管理员并发协议；`allow/deny` 仅投影/校验，尚未被桌面其他动作（发送、文件等）强制执行；真实群协议权限同步未接。
- scope 仅存储/显示，未在各动作按 messages/files 范围执行；到期仅按当前时间投影，无后台清理任务。
- 撤销成员状态从 `messages.db` 当前快照重核；无群组增删/成员管理/撤权动作（仍由 CLI/核心维护）；无多端同步。
- 未真实浏览器端到端、键盘/可访问性、双机/平台验收；其余 D3/D4/D5 任务仍 NOT_RUN。

## 回退

还原 `crates/asend-core/src/storage.rs`、`crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs}`、`docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md`；还原 `m1-desktop-v0102-loop/tasks.md` D3.5 与 `WORK.md`；删除本证据与测试数据。
