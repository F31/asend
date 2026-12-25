# local-acceptance-009

2026-12-25，基线 HEAD `6c3a28c`，工作目录 `/mnt/e/projects/asend`。任务：执行 `kill -9`（SIGKILL）进程强制终止一致性演练，并在发现崩溃遗留临时文件问题后先写失败测试、再最小修复。环境：Linux x86_64；`cargo build --release -p asend-cli -p asend-desktop --locked --offline` 退出 0；演练脚本位于仓库外 `/tmp/opencode/kill9_accept.py`、`/tmp/opencode/kill9_sqlite_wide.py`。

## 首轮发现：强杀遗留状态临时文件累积

- 桌面 JSON 强杀：启停 `asend-desktop serve` 共 **40 个周期**；每周期先确认 `desktop-preferences.json` 存在并成功提交，随后后台线程循环 `PUT /api/v1/preferences`（有效 schema，`base_revision` 递增），主线程在 0.5～12ms 后向服务进程发送 `SIGKILL`。
- 首轮结果：`valid_after=40`（40/40 正式文件均为完整可解析 JSON，schema/字段校验通过）、`restart_ok=39`（每个后续周期均能重新取得数据目录锁并读取）、`put_success=48`、`killed_inflight=40`；但 **`leftover_tmp_max=30`、`leftover_tmp_total=582`**（每周期检查到的 `.desktop-preferences.json.<pid>.<counter>.tmp` 数量累计）。正式文件始终是旧值或新值的完整提交，未出现半写；问题为进程在 rename 前被强杀后遗留的唯一临时文件会跨重启持续累积。
- 先写失败行为测试：在 `crates/asend-core/tests/data_dir_persistence.rs` 新增 `writable_data_dir_cleans_only_stale_state_temp_files_after_lock`，断言可写 `DataDir` 取得独占锁后仅清理符合 `.NAME.<pid>.<counter>.tmp` 的遗留临时文件，保留正式文件/普通用户文件/非匹配隐藏文件，且被锁阻塞的第二写者不得清理活跃写者的临时文件。首跑 `cargo test -p asend-core --test data_dir_persistence --locked --offline` 退出 **101**，6 passed/1 failed：`stale state temp must be removed`。
- 最小实现：
  - `crates/asend-core/src/persist.rs`：新增 `cleanup_stale_temp_files(root)` 与严格文件名判定（`.` 前缀、`.tmp` 后缀、文件名中间保留点、pid 与 counter 均为十进制数字、仅删除普通文件、忽略 `NotFound`）。
  - `crates/asend-core/src/data_dir.rs`：`DataDir::open_writable` 在成功取得独占目录锁后调用清理，避免误删活跃写者临时文件；目录读取/删除异常返回 `DataDirError::Io`。
- 修复后：单测 **7 passed**；重跑桌面强杀 40 周期：`valid_after=40`、`restart_ok=39`、`put_success=31`、`killed_inflight=40`、**`leftover_tmp_max=1`、`leftover_tmp_total=26`**（每次强杀后最多只有当前在途请求的 1 个临时文件，下一次可写打开即清理；最终重启后临时文件数 **0**），最终正式文件 revision=33/volume=52 合法。

## SQLite 强杀与重启恢复

- 单成员基线演练（`kill9_accept.py`）：先 `group-save epoch=1` 成功；随后 80 次尝试 `epoch=2..81`，进程启动后 0.2～18ms 发 `SIGKILL`；结果 80 次均被强杀未完成，80/80 `sqlite3 PRAGMA integrity_check` 返回 `ok`，80/80 `group-show` 成功且 epoch 单调、members=1；之后 `group-save epoch=82` 与 `group-show` 成功。
- 32 成员宽时间窗演练（`kill9_sqlite_wide.py`）：每轮写入 32 个成员，延迟随机 5～120ms 后终止，100 次尝试：`kill_attempts=52`、`sigkilled=51`、`completed=49`、`epochs_advanced=52`；100/100 `PRAGMA integrity_check=ok`，100/100 `group-show` 成功，每次读到旧提交或新提交的完整 epoch + 32 成员，未出现部分成员/残缺事务；最终 `group-save epoch=102` 成功、integrity ok、`group-show epoch=102 members=32`，总耗时 11.93s。SQLite WAL 伴随文件在强杀后存在，但下一次打开即恢复一致。

## 回归检查

- `./scripts/ci-check.sh` 退出 0：fmt/check/clippy `-D warnings`、architecture 22、六目标 feature check、`cargo tree`、全量测试 **80 个 result、307 passed、0 failed**、openspec strict **127 passed**。
- `./scripts/baseline.sh` 退出 0：分页 120 会话/20 条 → 6 页、每页 3 批/共 18 查询、RSS 增量 192 KB；16 MiB + 20 消息 `file_ms=1593 failures=0`。
- Windows GNU 目标 `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu --locked --offline -- -D warnings` 退出 0。
- 原生 Windows MSVC（VS18 `vcvars64.bat`、rustc 1.96.0、`-j 1`）：定向 `cargo test -p asend-core --test data_dir_persistence --locked --offline -j 1` 退出 0，**7 passed**（含新增临时文件清理测试）。
- `git diff --check` 通过。

## 变更文件

- `crates/asend-core/src/data_dir.rs`：取得独占锁后清理遗留状态临时文件。
- `crates/asend-core/src/persist.rs`：`cleanup_stale_temp_files` 与严格临时文件名匹配。
- `crates/asend-core/tests/data_dir_persistence.rs`：新增失败到通过的清理/不误删/锁语义测试。

## 未测项（NOT_RUN）

- 真实断电、存储控制器缓存丢失、介质损坏/掉盘；本轮仅进程 `SIGKILL`，不等同断电耐久。
- Windows/macOS 上的强杀累积演练（仅 Linux 强杀演练 + Windows 原生定向单测）。
- 真实双机/跨网卡/弱网、移动真机/Tauri/系统宿主、GH Actions 托管 runner（需明确授权推送）、发布签名/安装包/Windows 服务化/FAT/长时高并发 Windows 基准。

## 回退方式

- 还原 `data_dir.rs` 清理调用、`persist.rs` 清理函数与 `data_dir_persistence.rs` 新测试，删除本证据并撤销 `WORK.md`/`docs/architecture.md` 对应记录；数据格式/schema/协议未改变，无需迁移。
- 仓库外临时脚本与目录（`/tmp/opencode/kill9-accept*`、`kill9-sqlite-wide*`、日志）可直接删除。

## 下一步

- 剩余验收均需外部环境或明确授权：macOS/移动真机/Tauri 系统宿主、真实双机/跨网卡/弱网、真实断电/介质损坏、GH Actions 托管 runner（授权推送当前本地提交后触发）、发布签名/Windows 安装包/服务化/FAT/长时 Windows 高并发基准。
