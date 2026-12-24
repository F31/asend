# M0.4cj 无头 node 启动信任撤销

- 日期：2026-12-22
- 范围：`m1-node-revoke`
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；CLI 子进程 + 环回 TLS 端到端
- 边界：**仅启动参数撤销并持久化；未实现在线热撤销/撤销管理命令/恢复信任/配对流程/文件与群组业务；双机与平台验收 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/pairing.rs`：`BindingStore` 新增只读 `revoked()`；沿用既有 `revoke()` 移除绑定并记录 revoked。
- `crates/asend-cli/src/main.rs`：新增可重复 `--revoke ENDPOINT`（32字节hex），需主体配置，非法/缺值退出2；接受模式加载 bindings.json、合并 `--trust` 后应用 `--revoke`；连接循环前克隆 revoked 快照传入 `accept_one`（此前传空切片）；ready `trusted` 反映撤销后绑定数；bindings.json 保存撤销后的状态。
- `crates/asend-cli/tests/node.rs`：端到端测试扩展：正常接入/重启后以 `--revoke client_endpoint` 启动断言 trusted=0 且原客户端 `connect_business` 失败；停机后再去掉 `--revoke` 重启仍 trusted=0；非法 `--revoke` 纳入退出2测试（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 158 通过（端到端测试扩展） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 107 passed, 0 failed |

## 未测项与已知限制

- 仅启动时撤销，不支持在线热撤销/连接中撤销/管理子命令/恢复信任；撤销优先于同次 `--trust`（未单独测试冲突组合）。
- revoked 快照在连接循环前复制一次；本卡撤销集合不会在线变化。
- 未验证 revoked 对 TLS 层拒绝与 Hello 层拒绝的区分；测试只断言 connect_business 失败。
- 真实双机/网络故障/断电/Windows/NFC/K06/独立实现/M0 复核 NOT_RUN。
- 回退：还原 `pairing.rs`、`asend-cli/src/main.rs`、`asend-cli/tests/node.rs`，删除本变更/证据并还原 `m1-node-runtime/tasks.md` 与 `WORK.md`。
