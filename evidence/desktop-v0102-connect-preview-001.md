# M0.4ei 桌面连接邀请预览/配对码校验切片（D3.1a）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D3.1a（D3.1b 真实配对会话/双向核验保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅本地配对码解析预览与邀请码生成；不建立网络配对会话、不自动确认/绑定、不展示真实二维码图像。**

## 变更

- `crates/asend-desktop/src/main.rs`：
  - `POST /api/v1/connect/preview`（令牌）：body `{code}`；用 core `PairCode::parse` 严格解析 `asend-pair:1:...`，拒绝零字段/非法格式；返回规范化 code、domain/peer/endpoint/nonce、`valid=true`、`preview_only=true`、`network_pairing=false`、`requires_remote_code_verification=true`；非法 400 `INVALID_PAIR_CODE`。
  - `POST /api/v1/connect/invite`（令牌+同源 Origin）：body `{domain,peer}`；写前 `recheck_write_permission`；加载/生成 `data_dir` 身份，随机 16 字节 nonce 组成 `PairCode` 邀请码；返回同上预览字段与 `expires_window_secs=120`；仅预览不启动监听/连接/绑定；非法 400 `INVALID_PAIRING_INVITE`。
  - 安全权限矩阵补充 connect preview/invite。
- 前端新增“连接与邀请”面板：配对码输入与预览、邀请域/Peer 输入与生成、结果卡（code/域/Peer/端点/仅预览提示）、错误码；明确未建立网络会话。
- 测试扩展：预览未认证 401、邀请码生成并可被 core `PairCode::parse` 解析、preview 字段/端点一致、preview_only/network_pairing=false/requires_remote_code_verification=true、非法码 400、零域邀请 400、静态资源断言。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 0 | 通过 |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，181 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- D3.1b 未实现：真实配对监听/连接 TLS 会话、二维码图像生成/扫描、双方本地码交换、显式远程码/决定双向核验、配对超时/取消/连接上限、Confirmed 后 pending 绑定落盘/冲突处理均未接入桌面 API；当前邀请码不是活跃会话（无 nonce 会话状态）。
- 无真实浏览器二维码展示/相机/扫码；未做真实双机配对/平台验收（NOT_RUN）。
- 邀请码生成会生成身份文件（无身份时）；未加密身份目录/未做身份轮换/吊销与桌面配对联动。
- 未实现配对码复制/剪贴板/分享；无多会话并发管理。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs,tests/frontend_contract.mjs}`、`docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md`；还原 `m1-desktop-v0102-loop/tasks.md` D3.1a/b 与 `WORK.md`；删除本证据。
