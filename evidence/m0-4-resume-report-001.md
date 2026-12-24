# M0.4ac 恢复报告总时限

- 日期：2026-12-22
- 范围：发送端 RESUME_STATE 列表使用单一 30s（manifest_page）总时限，超时错误并丢弃半份列表
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**超时后未主动关闭旧 C/未通知接收端暂停；人工确认 300s、CHECK 异步 60s、票据过期区分提示、原 C 身份严格绑定、正式基准/双机等仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/transfer/send.rs`：`resume_file_transfer_io` 计算 `report_deadline = Instant::now() + timeouts.manifest_page`；每轮按剩余时间接收 ResumeState；剩余为 0 返回 `Io("resume state timeout")`；超时后局部 ranges 丢弃。
- `crates/asend-core/tests/m0_4_file_timeouts.rs`：新增 `resume_report_uses_single_total_timeout`（先红灯：逐页延迟 100ms、总时限 150ms，旧实现继续等待 ACCEPT 得到 resume accept timeout；实现后得到 resume state timeout）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 91 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 41 passed, 0 failed |

## 未测项与已知限制

- 超时仅返回错误，不主动发送取消/关闭旧 C；接收端状态由调用方处理。
- 总时限仅覆盖 RESUME_STATE 列表；后续 ACCEPT 仍使用单独的 manifest_page 超时；未对恢复报告 30s 与后续流程合并总时限。
- 未做人工确认 300s、CHECK 异步 60s、票据过期区分提示、原 C 严格绑定。
- 测试依赖真实睡眠 100ms 间隔，CI 高负载下可能需放宽时序；当前本机通过。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 send 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
