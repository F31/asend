# M0.4cs M1 node 负向与恢复边界测试

- 日期：2026-12-22
- 范围：`m1-node-runtime` 任务 2.3（负向、恢复与权限/撤权边界测试）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + 环回测试
- 边界：**仅本机负向/恢复边界；真实双机、断电、Windows/NFC/K06、ND01/ND02/ND41、独立实现仍 NOT_RUN。**

## 新增测试

- `node_fails_to_start_when_listen_port_is_occupied`：预先占用 127.0.0.1 端口后启动 node，断言退出1、stderr 含 `asend-node listen failed`、stdout 无 ready。
- `node_rejects_corrupt_store_without_overwriting`：data-dir 中 messages.db 写非法字节后以接受模式启动，断言退出1、stderr 含 `asend-node store failed`、原文件字节不变、stdout 无 ready。

## 已有边界覆盖（本次核对）

- 非法/缺失/零值 flags、非法 trust/revoke/domain/peer 退出2；半身份目录失败不生成 key；损坏 bindings.json 不覆盖；启动 `--revoke` 后原客户端握手失败且重启保持；错误 target Envelope 回 result=3 且客户端 Rejected；连接关闭/停机排空/端口关闭；固定写/排队恢复与损坏状态错误路径。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过（随后全量验证前执行） |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 162 通过（新增 2 CLI 边界测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 114 passed, 0 failed |

## 未测项/已知限制

- 2.1 正式设计评审、2.2 节点主体剩余能力（配对流程、文件/群组命令、桌面/双机）未完成。
- 2.4 ND01/ND02/ND41 与真实 r2 全套回归/附件25证据未执行（NOT_RUN）；3.1 验收评审未执行。
- 普通畸形 TLS 客户端路径未新增稳定测试（stdout/stderr 交错，已移除该测试片段）；真实网络异常仍未测。

## 回退

- 移除两个新增 CLI 测试，还原 `openspec/changes/m1-node-runtime/tasks.md` 2.3 未勾选状态与 `WORK.md` 该卡记录，并删除本证据。
