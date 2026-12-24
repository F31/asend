# M0.4du 桌面公告版本/确认/更正/幂等闭环（D3.4）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D3.4
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**桌面本地单用户公告闭环（版本/确认/更正/待核实/幂等）；未接群协议同步、多成员统计或真实浏览器端到端。**

## 接口

- `GET /api/v1/notices`（令牌）：返回 `notices[]`（`notice_id/version/body/updated_ms/acknowledged_version/needs_acknowledgement`）与 `pending_acknowledgement`；仅打开/读取不登记确认。
- `POST /api/v1/notices`（令牌+同源 Origin）：body `{operation_id, notice_id, base_version, body}`。
  - `base_version=0` 发布；等于当前版本更正并递增版本、清空已确认版本（需重新确认）。
  - 相同 `operation_id` 且同请求重放 → 返回原 `version`；不同请求复用 → 409 `OPERATION_CONFLICT`；旧 base/未来 base → 409 `VERSION_CONFLICT`。
  - body 非空、非纯空白、≤4096 字节、拒绝非换行/制表控制字符；ID 限定 ASCII 字母数字 `-` `_`（操作键另允许 `.`）。
- `POST /api/v1/notices/{id}/ack`（令牌+同源 Origin）：body `{operation_id, version}`。
  - 仅当前版本可确认；旧版本（公告已更正）→ 409 `VERSION_CONFLICT`；重复操作键同请求重放幂等；缺失公告 404 `NOTICE_NOT_FOUND`。
  - 只写确认版本，不把消息/通知标为已读。
- `GET /api/v1/notices/operations/{operation_id}`（令牌）：返回 `status=applied` 或 `unknown`，用于响应丢失后的待核实查询。
- 写前 `recheck_write_permission` 复核令牌/Origin/数据目录/目标文件可写；请求体上限 16 KiB（认证后 413）。
- 文件 `<data-dir>/desktop-notices.json`：`{notices, operations}`；临时文件写入 + `sync_all` + rename；损坏/字段非法返回 500 `CORRUPT_NOTICES` 且不覆盖。
- 前端：公告 ID/正文发布/更正表单、公告列表（版本、正文、待确认/已确认、确认按钮）、错误码显示；使用 `textContent` 渲染避免注入。

## 变更文件

- `crates/asend-desktop/src/main.rs`：公告校验/存储/发布/确认/操作查询函数、GET/POST 路由与锁、错误码。
- `crates/asend-desktop/assets/{index.html,style.css,app.js}`：公告表单、列表、确认与发布交互。
- `crates/asend-desktop/tests/snapshot.rs`：公告完整生命周期测试（发布/重放/查询、确认/重放、更正重置、旧版确认冲突、旧 base 冲突、操作键冲突、空/超长正文、非法 ID/路径、缺失 404、持久化内容、无正文/消息计数不变、静态断言）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 175 通过（测试扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 公告为桌面本地存储，尚未经群协议分发/同步到多端，无多成员确认统计与发布者/管理员权限模型；确认仅代表本机用户。
- 公告正文以明文保存在 `desktop-notices.json`（本地桌面数据目录自然边界）；未加密、未迁移旧库、无容量清理；操作日志随写入增长无上限。
- 待核实查询可确认操作是否已应用，但无独立两阶段 pending 状态；响应丢失后由客户端重试同操作键或查询。
- 未真实浏览器端到端验证（同源 POST Origin 自动携带、CSP、可访问性），无平台打包/双机/断电测试。
- 原子写未 fsync 父目录、无多进程文件锁；单进程内 Mutex 串行；只读目录权限分支未在 root 环境实际触发验证。
- 其余 16 页投影/动作、NodeRuntime 托管、真实双机/平台验收仍 NOT_RUN。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/style.css,assets/app.js,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` 对应勾选与 `WORK.md`；删除本证据与测试产生的数据文件。
