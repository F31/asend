# M0.4cg 无头 node 信任绑定持久化

- 日期：2026-12-22
- 范围：`m1-node-bindings-store`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + 环回 TLS 端到端
- 边界：**保存非原子、无备份/文件锁/权限加密/撤权命令/热加载/配对流程/文件与群组命令；双机、断电、Windows/NFC/K06、独立实现、M0 复核 NOT_RUN。**

## 变更文件

- `crates/asend-cli/src/main.rs`：接受模式启动时若 `data-dir/bindings.json` 存在则 `BindingStore::load`，失败 stderr `asend-node bindings failed` 退出 1 且不覆盖；不存在则空 store；合并 `--trust` 条目；ready `trusted=N` 为合并后数量；runtime 成功停机后保存 bindings.json，保存失败退出 1。
- `crates/asend-cli/tests/node.rs`：端到端测试扩展：首次信任接入停机后断言 bindings.json 存在，去掉 `--trust` 重启断言 `accept=on trusted=1` 且同客户端可再次握手并输出 accepted peer；新增损坏 bindings.json 启动退出1且原字节不变测试（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 158 通过（新增 1 CLI 损坏文件测试；端到端扩展重启恢复） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 104 passed, 0 failed |

## 未测项与已知限制

- bindings.json 直接写入、无临时文件/原子替换/备份/文件锁；崩溃窗口可能损坏，下次启动报错退出1。文件无额外权限限制（内容为公开标识/绑定状态，不含密钥）。
- 无动态信任/撤权命令/热加载/多实例并发保护；只验证单客户端重启恢复。
- 接受连接仍立即丢弃，无业务消息/文件/群组命令、并发与排空指标。
- 真实双机/网络故障/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
