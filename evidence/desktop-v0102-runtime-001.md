# M0.4ee 桌面 NodeRuntime 托管与管理（D4.1）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.1
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**桌面后端托管本机 NodeRuntime（身份/绑定/监听/信任撤销/停止）；未做真实双机业务会话验收、桌面发送/配对动作。**

## 变更

- `crates/asend-desktop/Cargo.toml`：tokio 增加 `sync` feature（既有依赖，无新外部 crate）。
- `crates/asend-desktop/src/main.rs`：
  - 状态新增 `RuntimeHost`（停止通道/后台任务）与 `RuntimeStatus`。
  - `GET /api/v1/runtime`（令牌）：返回 `state/running/listen_addr/endpoint_id/domain_id/peer_id/started_ms/last_error/identity_present/bindings{trusted,revoked}/capabilities`，不返回身份私钥。
  - `POST /api/v1/runtime/start`（令牌+Origin）：body `{listen,domain,peer}`；加载/生成 `data_dir` 身份（`cert.der`/`key.pk8`），加载 `bindings.json`/`messages.db`，构造 `BusinessConfig`（`envelope`,`durable_receipt`,`group_v1`），`NodeRuntime::start` + `listen`；后台任务循环 `accept_one`，会话交给 core `handle_message`；运行中重复启动返回 409 `RUNTIME_RUNNING`；非法配置 400 `INVALID_RUNTIME`，监听失败 `RUNTIME_LISTEN`。
  - `POST /api/v1/runtime/stop`：body `{}`；发送停止信号，等待连接排空（超时 10s 或运行时 shutdown_timeout），必要时 abort，保存绑定，`runtime.shutdown`，清运行状态；重复停止幂等。
  - `POST /api/v1/runtime/trust` / `revoke`：仅在运行时停止时修改 `bindings.json`（注册并激活/撤销），运行中返回 409 `RUNTIME_RUNNING`；无内容日志。
  - 所有写动作复用令牌/Host/Origin/权限复核；运行时连接只做 core 消息处理，不打印消息正文。
  - 前端新增“节点运行时”面板：状态/监听/端点/身份/绑定计数，启动/停止、信任/撤销表单与错误态；刷新同步重载。
  - 安全权限矩阵补充 runtime 相关接口与残余风险。
- 测试：新增独立 desktop runtime 集成测试：未认证 401、初始 stopped/identity absent/trusted 0、停止时信任/撤销、启动本地回环监听、身份文件生成、endpoint 64hex、TCP 探测监听端口、重复启动 409、运行中改绑定 409、非法 start 400、停止/再次停止、快照仍 200、静态断言；共 180 测试。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，**180 测试**（新增 desktop 1 个） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 真实双机 TLS/业务会话 `HELLO`/`AGREE`/Envelope 收发/回执/关闭握手未验证；测试只探测监听端口与生命周期，接受循环错误路径未用真实对端触发。
- 信任/撤销仅在运行时停止时写入；运行中不接受绑定变更（需先停止）。
- 桌面发送 Envelope/配对（D1.4/D3.1/D4.2）未暴露动作；NodeRuntime 尚未连接文件/群/接力业务动作。
- 未实现运行中动态身份轮换/吊销/账号切换/信号退出联动；serve 进程 SIGTERM 不保证调用 runtime.stop（仅测试显式 stop）。
- 监听地址由调用方指定，未默认强制回环（真实 LAN 场景需后续权限/策略与真实验收）；无真实浏览器/平台/断电/弱网验收。

## 回退

还原 `crates/asend-desktop/{Cargo.toml,src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs}` 及 `Cargo.lock` 对应 feature 变化；还原 `docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md` runtime 行、`m1-desktop-v0102-loop/tasks.md` D4.1/D1.4 注记与 `WORK.md`；删除本证据与测试数据。
