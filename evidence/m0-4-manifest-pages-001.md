# M0.4w 清单分页字节预算

- 日期：2026-12-22
- 范围：P06/K05.2 清单分页：每页至少一条、至多 50 条、编码帧不超过控制帧上限、不跨页拆条
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**2 MiB 全局清单缓冲预算、接收端原始页/索引预算、REJECT、CHECK/READY/COMMITTING 超时器、正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/common.rs`：新增 `manifest_page_len` 与 `manifest_pages`；按 ≤50 条且编码帧 ≤`MAX_CONTROL_FRAME` 贪心分页；单条超限返回 `InvalidManifest`；增加单元测试 `manifest_pages_respect_byte_budget_and_flatten`（先写红灯）。
- `crates/asend-core/src/transfer/send.rs`：发送端改用 `manifest_pages`，删除固定 50 条 chunks 路径；page 连续、仅末页 last=1。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 84 通过（新增 1 单测） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 35 passed, 0 failed |

## 未测项与已知限制

- 仅按协议固定 `MAX_CONTROL_FRAME=65,536` 计算，未使用会话协商后的更小 `max_control` 做分页；若协商值小于 65,536，需后续传入会话上限。
- 未实现 2 MiB 全局清单处理缓冲预算/流式索引，发送端仍一次性构造全量 `wire_entries`。
- 未做接收端每页原始预算统计/超额拒绝、REJECT 帧、CHECK/READY/COMMITTING 超时器。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 common/send 改动、删除单测与新 OpenSpec 变更、删除本证据并还原 WORK/勾选。
