# M0.4cw 配对→节点接受→发送→AGREE激活 集成验证

- 日期：2026-12-22
- 范围：`m1-node-runtime` 2.2b 拆分与配对业务接入验证
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无源码/依赖改动；CLI 子进程 + 环回 TLS/SQLite
- 边界：**仅环回最小配对业务接入；图形/取消/多连接窗口、文件/群组命令、桌面接口、真实双机仍 NOT_RUN。**

## 变更

- 扩展 `pair_cli_exchanges_codes_and_persists_pending_binding`：
  1. 两个 `asend-cli pair` 进程交换 PairCode，双方 bindings.json 保存 Pending。
  2. 启动 `asend-cli node`（同一 server data-dir，不传 `--trust`），ready 断言 `accept=on trusted=1`。
  3. 用客户端身份与 `--trust` 执行 `asend-cli send` 文本 Envelope，断言退出0且 `state=delivered`。
  4. 节点输出 `accepted peer=<client endpoint>` 与 `envelope duplicate=false count=1 receipt=true`；SIGTERM 后退出143并 stopped。
  5. 重新加载 server bindings.json，断言 client endpoint 状态经业务 AGREE 激活为 `Active`。
- 任务拆分：`2.2b`→`2.2b1`（配对最小流程与业务接入，已勾选）+ `2.2b2`（文件/群组命令、桌面接口、真实双机，未完成）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 164 通过（测试扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 115 passed, 0 failed |

- `m1-node-runtime` 提升为 **7/10**（剩 2.2b2、2.4b、3.1 未完成）。

## 未测项/限制

- 配对图形确认/取消/超时交互/二维码/多连接窗口未测；配对后 pending 过期边界未跑。
- 无文件/群组业务命令、桌面共用接口、真实双机/断电/Windows/NFC/K06/独立实现/M0 复核（NOT_RUN）。
- ND01/ND02/ND41 与附件25证据仍未执行。

## 回退

- 移除新增集成测试片段，还原 `openspec/changes/m1-node-runtime/tasks.md` 2.2b 原条目与 `WORK.md` 该卡记录，删除本证据。
