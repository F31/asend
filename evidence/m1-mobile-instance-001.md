# M0.4dp 移动实例最小辅助流程原型

- 日期：2026-12-22
- 范围：`m1-mobile-instance`（推进 `m1-mobile-background` 2.2）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；新增 workspace crate，无新增外部依赖；核心库测试
- 边界：**仅 Rust 侧显式实例生命周期与只读快照辅助流程；未实现 Android/iOS 工程、JNI/Swift 绑定、Keystore/Keychain、后台任务/推送、权限 UI、真机证据；2.3/2.4/3.1 NOT_RUN。**

## 变更文件

- `crates/asend-mobile/`（新增 workspace 成员，仅依赖 `asend-core`）：`MobileInstance::open(dir)` 缺失 messages.db 返回 `NotFound` 且不建库；`snapshot()` 经 `read_snapshot` 返回脱敏元数据；`close()` 幂等释放存储，之后 `snapshot()` 返回 `Closed`；`is_open`/`data_dir`；不暴露存储句柄/正文。
- `Cargo.toml`/`Cargo.lock`：加入 asend-mobile。
- `crates/asend-mobile/tests/instance.rs`：生命周期测试（缺失库、open/snapshot、close/Closed/重复 close、reopen、counts/投递元数据）。
- `m1-mobile-background` 2.2 勾选（仅 Rust 实例辅助流程）；进度 **4/7**；`m1-mobile-instance` 已归档并更新主 specs。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 174 通过（新增 1 mobile 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 125 passed, 0 failed |

## 未测项/限制

- 无 Android/iOS 原生壳/JNI/Swift/UniFFI 绑定、平台安全存储、后台调度/推送、权限/账号切换视图、切网/低电量/系统终止负向。
- 未实现 UI 或真实辅助流程入口；Rust 实例测试不替代真机后台/推送证据。
- 2.3 权限撤权/离线恢复负向、2.4 真机/模型证据、3.1 联合验收 NOT_RUN。

## 回退

- 删除 `crates/asend-mobile/`，从 `Cargo.toml`/`Cargo.lock` 移除成员，删除 `m1-mobile-instance` 归档/证据并还原 `m1-mobile-background/tasks.md` 与 `WORK.md`。
