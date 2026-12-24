# M0.4dt 桌面通知/声音偏好读写闭环（D1.3b/D2.4/D3.3）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D1.3b（本地写权限复核）、D2.4（ALERTS/AUDIO 读模型）、D3.3（偏好持久化与通知不等于已读）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**桌面本地偏好读写闭环；不含跨设备/群成员权限模型；真实浏览器/平台通知与音频适配、真实文件锁未验证。**

## 接口与持久化

- `GET /api/v1/preferences`（需 `X-Asend-Token`）：返回 `api_version=1`、`revision`、`preferences`；文件不存在返回 `revision=0` 默认值且不落盘。
  - `alerts`：`notifications_enabled`、`sound_enabled`、`show_preview`、`suppress_multi_device`、`do_not_disturb`、`taskbar_flash`、`badge_enabled`（默认按原型：除 DND/taskbar 外为 true，suppress_multi_device=true）。
  - `audio`：`volume` 0..=100（默认32）、`tones` 映射 10 类事件到 7 种已知提示音（默认 `[清泉,轻叩,双铃,双铃,上扬,星点,静音,回声,双铃,上扬]`）。
- `PUT /api/v1/preferences`（需令牌+同源 Origin）：body 仅 `base_revision` 与完整 `preferences`。
  - 校验严格：限定字段、布尔类型、音量范围、10 事件全部映射到已知音效；否则 400 `INVALID_PREFERENCES`。
  - 幂等：`base_revision` 小于当前但内容等于当前 → 返回 200 当前修订；`base_revision` 等于当前且无变化 → 不增修订；相同内容重试安全。
  - 冲突：旧 base + 不同内容、或未来 base → 409 `VERSION_CONFLICT`。
  - 提交前 `recheck_write_permission`：重新校验令牌、同源 Origin、数据目录为目录、目标文件非只读；写失败映射 403 `DENIED`/500 `IO_ERROR`。
  - 原子写：`.desktop-preferences.tmp` 写入 + `sync_all` + rename；失败清理临时文件；损坏文件读取返回 500 `CORRUPT_PREFERENCES` 且不覆盖。
  - 请求体上限 16 KiB：超限且已认证返回 413 `PAYLOAD_TOO_LARGE`；未认证仍 401。
- 文件：`<data-dir>/desktop-preferences.json`，内容 `{revision, preferences}`，不含消息/密钥/剪贴板。
- 前端：`assets/index.html` 增加通知与声音表单（7 个开关、音量、保存按钮、修订/错误状态）；`app.js` 加载 GET、保存 PUT（携带 `base_revision` 与令牌），失败显示错误码；刷新同时重载快照与偏好。

## 变更文件

- `crates/asend-desktop/src/main.rs`：preferences 默认值/严格校验/读取/原子写入/权限复核/GET+PUT 路由/请求体读取（Content-Length 上限）/新错误码与状态映射（409/413）。
- `crates/asend-desktop/assets/{index.html,style.css,app.js}`：偏好表单与读写交互。
- `crates/asend-desktop/tests/snapshot.rs`：偏好默认值、无令牌 401、无 Origin 403、保存 200 revision=1、落盘内容无正文、幂等重试 revision 不变、旧 base 冲突 409、未来 base 409、非法音量/字段 400、16KiB 上限 413、保存前后快照 counts 不变、前端静态断言。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 175 通过（测试扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 真实浏览器端到端未执行：未验证浏览器对同源 PUT 自动携带 `Origin`、CSP 下表单/脚本实际运行、无真实 WebView/Tauri；当前仅 HTTP 协议测试与静态资源断言。
- 未实现每会话提醒规则、试听音频播放、系统音量/振动/任务栏闪烁/角标平台适配（原型中为演示）；未接入真实通知系统。
- 权限复核仅覆盖本地会话令牌/同源 Origin/数据目录与目标文件可写；群成员/管理员等域权限模型未实现（随 D3.5）。
- 原子写已 fsync 临时文件并 rename，但未 fsync 父目录、无多进程文件锁；单 `serve` 进程内以 Mutex 串行。
- 未做真实断电/崩溃恢复/只读目录权限测试（环境/权限未构造）；消息/投递未读状态未改动只验证 counts 不变。
- 其余 16 页投影/动作、NodeRuntime 托管、双机/平台验收仍 NOT_RUN。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/style.css,assets/app.js,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` 对应勾选与 `WORK.md`；删除本证据与测试产生的数据目录文件。
