# M0.4dv 桌面托管/恢复缺条件只读投影（D2.7）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D2.7
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**仅只读“不可用/缺条件”投影；不实现托管或恢复动作，不展示无证据健康状态。**

## 接口

- `GET /api/v1/hosting`（令牌）：返回 `api_version=1`、`available=false`、`state="unavailable"`、`reason_code="NOT_IMPLEMENTED"`、`promised_auto_takeover=false`、`items=[]`、`checked_at_ms`、`missing=["grant_model","hosting_storage","double_authorization","revocation_health_evidence"]`。
- `GET /api/v1/recovery`（令牌）：同结构，`missing=["governance_replica","file_source_health","operator_views","drill_records"]`。
- 未认证返回 401 `UNAUTHORIZED`；无写方法/无伪健康字段/不承诺自动接管。
- 前端“托管与恢复”面板从两接口读取并显示状态、原因码、缺失条件；读取失败显示错误码；刷新同步重载。

## 变更文件

- `crates/asend-desktop/src/main.rs`：不可用投影构造、两 GET 路由与令牌校验。
- `crates/asend-desktop/assets/{index.html,app.js}`：托管与恢复面板、加载/错误显示、刷新绑定。
- `crates/asend-desktop/tests/snapshot.rs`：两接口未认证 401、认证后投影字段/空 items/缺失条件/不承诺自动接管、前端静态断言。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 175 通过（测试扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 托管/治理恢复真实实现、双层授权、单写/撤权/健康证据、运维视图与演练均未实现，属后续阶段门禁，相关真实验收 NOT_RUN。
- 仅本地只读投影；真实浏览器渲染/CSP/可访问性、双机、断电、平台打包均 NOT_RUN。
- 投影固定 `NOT_IMPLEMENTED`，未读取任何后端健康/拓扑数据；后续接入需替换为有证据数据源，不得复用当前静态缺条件充当完成态。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs}`；还原 `m1-desktop-v0102-loop/tasks.md` D2.7 与 `WORK.md`；删除本证据。
