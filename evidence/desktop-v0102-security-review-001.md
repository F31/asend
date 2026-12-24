# M0.4ec 桌面安全威胁模型/权限矩阵/安全头收口（D5.1）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D5.1
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**文档化威胁模型/权限矩阵/脱敏规则并强化 HTTP 安全头；真实浏览器/CSP/攻击实测与平台验收 NOT_RUN。**

## 变更

- 新增 `docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md`：
  - 资产与信任边界（会话令牌、正文/剪贴板、密钥、公告/草稿/偏好、绑定、文件任务、HTTP shell）；
  - 威胁与缓解：远端 CSRF、DNS rebinding、跨站读取、令牌泄漏、输入 DoS、路径/文件注入、损坏部分写、越权确认/发布、权限变化、伪造成功状态；
  - 当前端点权限矩阵（方法/认证/来源校验/约束/失败码）；
  - 脱敏与证据规则（不返回正文/剪贴板/密钥/文件路径；本地文本文件边界；错误不回显令牌/请求体；证据不含完整内容）；
  - 残余风险与未完成项（无本地 TLS、同用户进程信任、明文本地文件、D1.4/D3.5、真实浏览器/双机/平台 NOT_RUN）。
- `crates/asend-desktop/src/main.rs` 响应头强化：
  - 新增 `X-Frame-Options: DENY`、`Referrer-Policy: no-referrer`、`Cross-Origin-Opener-Policy: same-origin`、`Cross-Origin-Resource-Policy: same-origin`；
  - CSP 追加 `img-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'`。
- 测试扩展：静态 `/` 响应断言上述安全头/CSP；401 快照错误断言不含令牌/正文且保留安全头。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 178 通过（测试扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 真实浏览器 CSP 生效、Origin 自动携带、DNS rebinding 攻击、屏幕阅读器/可访问性端到端未执行；Tauri/WebView 未引入。
- 群成员/管理员权限模型与撤权重核（D3.5）未实现；权限复核当前仅本机会话令牌/Origin/目录/文件可写性。
- 本地 JSON 文件明文、无父目录 fsync、无多进程锁、无旧库迁移；断电/崩溃恢复未验。
- NodeRuntime 桌面托管/配对/真实网络（D1.4/D4.1）未实现；双机/平台/弱网/撤权/版本竞争真实验收 NOT_RUN。
- 威胁模型为当前已落地范围的文档化；后续接入真实网络/文件/托管动作需同步更新矩阵与测试。

## 回退

还原 `crates/asend-desktop/{src/main.rs,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D5.1 与 `WORK.md`；删除威胁模型文档与本证据。
