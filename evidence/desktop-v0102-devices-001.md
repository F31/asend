# M0.4dz 桌面设备接力/同步设置缺条件只读投影（D2.3）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D2.3
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅只读不可用投影；不实现接力记录、同步设置、剪贴板同步或目标确认动作。**

## 接口与界面

- `GET /api/v1/devices`（令牌）：
  - `relay`：`state="unavailable"`、`reason_code="NOT_IMPLEMENTED"`、`items=[]`、`missing=["relay_store","target_confirmation","dedup_loop_prevention"]`。
  - `sync`：`state="unavailable"`、`reason_code="NOT_IMPLEMENTED"`、`items=[]`、`missing=["sync_preferences","authorized_device_rules","expiry_and_dedup"]`。
  - `capabilities`：`relay_send/relay_receive/clipboard_sync/sync_preferences` 全 false。
  - 未认证返回 401 `UNAUTHORIZED`；无模拟成功状态。
- 前端新增“设备接力与同步”面板，展示两分区状态/缺条件、不自动复制剪贴板/执行命令提示及错误态；刷新同步重载。
- 添加 HTTP/静态测试覆盖 401、不可用字段、空 items、缺条件、能力 false 及静态资源断言。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 178 通过（测试扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 接力记录存储、发送/接收、目标确认、离线/过期/失败、显式复制/忽略、剪贴板同步、去重防回传及同步设置持久化均未实现（D3.2/D4.2），相关验收 NOT_RUN。
- 未监听剪贴板、未调用系统通知/剪贴板/任务栏能力；真实浏览器端到端/可访问性/平台/双机验收 NOT_RUN。
- 当前投影固定不可用，后续实现时必须替换为真实有证据数据源，不得复用本投影作为完成态。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D2.3 与 `WORK.md`；删除本证据。
