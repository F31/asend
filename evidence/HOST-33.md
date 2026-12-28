# HOST-33 配对 Pending 绑定过期后的 trusted 统计诚实性修复

2026-12-27，任务 **HOST-33**（修复真实双机观察项：配对 Pending 绑定 TTL 过期后握手已拒绝，但节点/守护/桌面 trusted 统计仍把过期记录计入）。基线 `3140687`（工作区含 HOST-19～HOST-32 未提交改动）；未提交、未推送。保留 `evidence/UI-GUIDE-01/` 与历史证据不动。

## 1. 问题与行为规则

- 现象：HOST-31 真实双机配对后等待超过 Pending TTL 300s，发送失败（握手拒绝），但 `asend-node ready ... accept=on trusted=1` 仍显示 1 条“信任”。
- 规则：`trusted` 只统计当前有效（Active，或未过期 Pending）绑定；已过期 Pending 不再计入 trusted，但持久化记录仍保留并由目录/绑定视图以 `expired=true` 诚实展示，直到显式清理/重新绑定；不删除历史绑定、不改 schema/协议/配对握手判定。
- 覆盖入口：`AppService::binding_counts`/`binding_view`（CLI pair 输出、桌面 runtime info/pairing）、`asend-node ready` trusted、桌面 `/api/v1/runtime/trust` 与 `/revoke` 响应 trusted。

## 2. 红灯（test-first）

新增 3 个行为测试，修复前失败：
- `crates/asend-core/tests/app_service.rs::binding_counts_exclude_expired_pending_entries`：Active 1 + 未过期 Pending 1 + 已过期 Pending 1，期望 `binding_counts.trusted=2`、`binding_view` entries=3 且 expired 项 `expired=true`、counts.trusted=2；修复前实际 3（`evidence/HOST-33/red-core.log`，退出 101）。
- `crates/asend-cli/tests/arc03_bindings.rs::node_ready_trusted_count_excludes_expired_pending_binding`：预置仅含过期 Pending 的 `bindings.json`，启动 node 期望 ready `accept=on trusted=0`；修复前实际 `trusted=1`（`red-cli.log`，退出 101）。停止后持久化记录仍保留 1 条且 `expired=true`。
- `crates/asend-desktop/tests/arc03_bindings.rs::desktop_runtime_binding_counts_exclude_expired_pending_entries`：过期 Pending 存在时 `/api/v1/runtime` trusted=0；新增 Active 信任（另一 subject）响应 trusted=1；撤销该 Active 后 trusted=0；修复前首个断言实际 1（`red-desktop.log`，退出 101）。

## 3. 最小实现

- `crates/asend-kernel/src/authorization.rs`：`BindingStore` 新增 `live_len(now)`，仅统计 Active 或 `expires_at_secs > now` 的 Pending；保持 `len()`（存储条数）与 `entries(now)`（含 expired 标记供诚实展示）语义不变。
- `crates/asend-core/src/app/bindings.rs`：`binding_counts.trusted` 改用 `store.live_len(now)`；`binding_view` counts.trusted 排除 `entry.expired`（entries 列表不变）。
- `crates/asend-cli/src/main.rs`：`asend-node ready` 的 `accept=on trusted=` 改用 `snapshot.store.live_len(SystemTime::now())`。
- `crates/asend-desktop/src/runtime.rs`：`/api/v1/runtime/trust`、`/api/v1/runtime/revoke` 响应 trusted 改用 `bindings.store.live_len(now)`。
- 未改协议/schema/数据库/外部依赖；配对 Pending 过期拒绝握手的行为保持不变。

## 4. 绿灯与回归

- 定向绿灯：core app_service 1 passed（`green-core.log`）、cli arc03_bindings 3 passed（`green-cli.log`）、desktop arc03_bindings 5 passed（`green-desktop.log`）。
- 回归：app_service 4 passed（`core-regression.log`）、cli node 20 passed（含未过期 Pending 仍 trusted=1、Active 重启 trusted=1、撤销后 trusted=0，`node-regression.log`）、architecture 29 passed（`architecture.log`）。
- `cargo fmt --all -- --check` 退出 0（`fmt.log`）；`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` 退出 0（`clippy.log`）。
- Windows MSVC release 重建：退出 0，`Finished release profile [optimized] target(s) in 2m 20s`（`build-msvc-release.log`）；`target/hosting-plan-b-windows-x64.zip` 更新：
  - `asend-cli.exe` SHA-256 `317e377c2975d8f03f9c91f58bd8fe50871b891e4090faa717bdfeb9d870a56d`
  - `asend-desktop.exe` SHA-256 `a3dd59d1ce82e6092d0202e00f0e2c22adc9240d9b6b3b9995a73bcb46311611`
  - `vcruntime140.dll` `d5e4d9a3e835fa679450145d6a7d94e36573a509317111904d9b3712c30d9066`（不变）
- 全量 `./scripts/ci-check.sh`：退出 **0**；112 个 test result 全部 ok，**394 passed / 0 failed**；openspec `Totals: 127 passed, 0 failed`（`evidence/HOST-33/ci-check-after-fix.log`、`ci-check.exit`）。

## 5. 边界与 NOT_RUN

- 本卡只修复统计诚实性，未自动删除过期 Pending 持久化记录；过期记录仍由 `entries(now)` 报告 `expired=true`，重新信任/配对时由既有 `cleanup_expired` 清理。
- 真实双机发现/群组/弱网及 HOSTING ND06～47 验收不在本卡范围，继续按优先级推进。

## 6. 回退方式

- 移除 `BindingStore::live_len`，恢复 `binding_counts`/`binding_view`/CLI ready/desktop runtime 的 `entries(now).len()` 或 `store.len()` 统计；删除新增 3 个测试、`evidence/HOST-33*` 与 `WORK.md` 行。不改 schema/协议，不删除历史证据。
