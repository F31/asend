# M0.4ew 跨端流程状态与缺条件投影（D4.3a）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.3a（D4.3b 真实双机文件/群/AI/托管/治理流程保持未完成）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅状态/缺条件只读投影；不伪造双机验证，不执行未实现跨端流程。**

## 接口与内容

- `GET /api/v1/flows`（令牌）：返回每个流程的 `local_verified`、`loopback_verified`、`dual_machine_verified=false`、`missing`：
  - pairing：local=true、loopback=true、缺 `dual_machine_platform`；
  - send：local=true、loopback=true、缺 `dual_machine_platform`；
  - relay：local=true、loopback=true、缺 `offline_retry`、`dual_machine_platform`；
  - files：local=true（控制面/只读投影）、loopback=false、缺 `file_data_transfer_runtime`、`dual_machine_platform`；
  - group：local=false、loopback=false、缺 `group_send_api`、`dual_machine_platform`；
  - assistant：local=true（确定性本地）、loopback=false、缺 `real_model_provider`、`cross_device_draft_sync`；
  - hosting：缺 `grant_model`、`hosting_storage`、`double_authorization`；
  - recovery：缺 `governance_replica`、`file_source_health`、`operator_views`；
  - platform：local=true（浏览器适配）、缺 `taskbar`、`system_clipboard`、`screen_reader_high_dpi`。
  - `rules.does_not_claim_dual_machine=true`。
- 前端新增“跨端流程与缺条件”面板：显示“未双机验证”状态、本地/回环验证与缺失条件；读取失败提示。
- 安全权限矩阵补充 flows GET。
- 测试扩展：未认证 401、规则不声称双机、send/relay 回环 true、files 仅本地、group/assistant/hosting 状态与缺条件、静态断言；前端契约脚本新增 flows mock/初始读取断言。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 0 | 通过 |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 所有 `dual_machine_verified` 固定 false，等待 D4.3b/D5.4 真实验收；该投影本身不执行跨端流程、不代表流程完成。
- 文件真实数据搬运、群发送 API、真实模型/跨端草稿同步、托管/治理恢复动作均未实现；D3.8/D3.1c 仍待后续门禁/图像/平台。
- 状态为静态能力声明，不检测当前设备在线/授权/健康；无历史证据链接/版本；
- 未真实浏览器端到端/双机/平台验收。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs,tests/frontend_contract.mjs}`、`docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md`；还原 `m1-desktop-v0102-loop/tasks.md` D4.3a/b 与 `WORK.md`；删除本证据。
