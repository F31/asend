# M0.4en 设备接力同步设置持久化与本地清空（D4.2b1）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.2b1（D4.2b2 离线/过期/超时失败/真实跨机平台保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**同步设置仅本地持久化与状态展示，不启动剪贴板监听/不自动发送；清空仅本机记录，不影响对端。**

## 接口与规则

- `GET /api/v1/relay/settings`（令牌）：返回 `revision`、`settings{mode,authorized_endpoints,expires_at_ms}`、`effective_mode`、`expired`、`auto_clipboard_listen=false`、`automatic_only_authorized`。
- `POST /api/v1/relay/settings`（令牌+Origin+权限复核）：
  - body `{base_revision, mode(manual|quick|auto), authorized_endpoints[], expires_at_ms|null}`；端点必须唯一且为 64 位十六进制；`auto` 必须至少一个授权端点；`expires_at_ms` 为空或 ≥1。
  - 写 `desktop-relay-settings.json`（临时文件+sync_all+rename）；`base_revision` 乐观并发：相同内容重放幂等返回当前修订，旧 base + 不同内容/未来 base → 409 `VERSION_CONFLICT`；非法输入 400 `INVALID_RELAY_SETTINGS`。
  - `auto_clipboard_listen` 恒为 false；auto 到期后 `effective_mode=manual`；不启动任何剪贴板监听。
- `POST /api/v1/relay/clear`（令牌+Origin+权限复核）：body `{}`；仅清空本机 `desktop-relay.json` 的 `records`，保留 `operations` 与同步设置，返回 `cleared`、`peer_content_preserved=true`；不删除/撤销对端记录或绑定。
- 前端发送区新增同步模式、授权端点、到期时间、保存同步设置、清空本地记录按钮与状态；仅本地表单保存，不监听剪贴板。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 0 | 通过 |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 测试覆盖

- 双桌面回环测试扩展：settings 初始 revision 0/manual/不监听；保存 auto+授权端点 → revision 1/生效 auto/仅授权 true；same 请求重放 revision 不变；旧 base 改 mode → 409 `VERSION_CONFLICT`；auto 空端点 → 400 `INVALID_RELAY_SETTINGS`；settings 文件落盘；清空 A 本地记录 cleared≥1 且 A records 为空，B 的 incoming ignored 记录仍在（不撤销对端）。

## 未测项/限制

- D4.2b2 未实现：离线判定/重试/超时失败展示、pending 过期禁用/清理、真实跨机/弱网/断电/平台验收；当前仅设置持久化与本地清空，`auto` 模式不执行任何自动投递或剪贴板同步。
- 授权端点只存储和校验格式/唯一性，未校验是否为当前 Active 绑定或随撤权自动降级；常用设备变化回手动/锁屏暂停/换钥暂停未实现。
- 清空仅清本机记录与 operations 保留；不撤销对端内容/绑定；无清空操作审计/幂等键（重复清空 cleared=0）。
- 未真实浏览器端到端/平台剪贴板/高 DPI/屏幕阅读器验收；D4.2b2/D4.4/D5.4 仍 NOT_RUN。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs,tests/frontend_contract.mjs}`、`docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md`；还原 `m1-desktop-v0102-loop/tasks.md` D4.2b1/b2 与 `WORK.md`；删除本证据与测试数据。
