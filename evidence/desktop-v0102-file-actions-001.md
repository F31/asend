# M0.4ef 桌面文件暂停/继续检查点动作闭环（D3.6）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D3.6
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**本地核心检查点控制面暂停/继续；实际数据搬运仍需对端，不实现真实双机/取消/拒绝动作。**

## 接口与行为

- `POST /api/v1/files/pause`（令牌+同源 Origin）：body `{operation_id, transfer_id}`：
  - 写前 `recheck_write_permission`；定位唯一 `files.sqlite` 转移摘要并构造 `TransferKey`；缺失 404 `TRANSFER_NOT_FOUND`，同一 transfer_id 多端点 409 `AMBIGUOUS_TRANSFER`。
  - 仅 `ARMED/WRITING/CHECK/RECOVER/READY` 可暂停；已 `PAUSED` 幂等返回；其他状态 409 `INVALID_FILE_STATE`；调用 core `FileManager::pause_on_disconnect`。
  - 操作键同请求幂等重放，不同请求复用 409 `OPERATION_CONFLICT`；记录写入 `desktop-files.json` 原子持久化。
- `POST /api/v1/files/resume`（令牌+同源 Origin）：body `{operation_id, transfer_id}`：
  - 仅 `PAUSED` 可继续；否则 409 `INVALID_FILE_STATE`；生成随机 `resume_id`，调用 core `resume_at_on`（当前 epoch）得到 ranges 与新 epoch，再 `accept_resume_on` 将状态置为 `ARMED` 并签发票据；返回 `state=ARMED`、`epoch`、`ranges`。
  - 操作键幂等/冲突；失败不写操作记录；状态变化由核心持久化。
- 保存证据：沿用 `GET /api/v1/files` 投影，仅 `state=SAVED` 且存在 32 字节 `final_digest` 时 `saved_evidence=true`；不因暂停/继续伪造保存成功。
- 前端文件任务卡：活动状态显示“暂停”，`PAUSED` 显示“继续”，显示成功状态/epoch 与错误码；安全权限矩阵补充接口。
- 测试新增独立 desktop 文件动作测试：未认证 401、Writing→PAUSED、暂停重放、操作键冲突、撤销操作冲突校验、PAUSED→ARMED/epoch≥1/ranges、恢复重放、非暂停再次恢复 409、缺失 404、非法输入 400、`desktop-files.json` 持久化、GET files 状态 ARMED、静态断言。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，**181 测试**（新增 desktop 1 个） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 仅控制面状态机：未启动真实数据传输/对端重连/断点续传网络流程；`ARMED` 后仍需真实对端发送数据，D4.2/D4.3 双机文件流程 NOT_RUN。
- 未实现取消/拒绝/保存动作（保存证据来自核心 SAVED 状态只读投影）；未实现文件选择器/实时进度/多任务分页。
- 权限复核目前仅令牌/Origin/目录/文件可写；D3.5 成员权限规则尚未按文件传输强制校验；未验证群组/文件作用域。
- 同 transfer_id 多端点转移返回 409 `AMBIGUOUS_TRANSFER`，桌面动作不支持按端点定向；操作日志增长无上限。
- 未真实浏览器端到端、可访问性、双机/断电/弱网、Windows/macOS/Linux 平台验收；其余 D4/D5 任务仍 NOT_RUN。

## 回退

还原 `crates/asend-desktop/{src/main.rs,assets/index.html,assets/app.js,tests/snapshot.rs}`、`docs/asend_V0.10.2_桌面端_威胁模型与权限矩阵.md`；还原 `m1-desktop-v0102-loop/tasks.md` D3.6 与 `WORK.md`；删除本证据与测试数据。
