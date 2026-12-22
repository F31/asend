# A06 掉电边界与双机验收（双进程演练）

- 日期：2026-12-22
- 范围：A06 双进程故障与恢复演练；双机同局域网验收与真实断电耐久未执行
- 工作目录：`/mnt/e/projects/asend`（非 Git 仓库，无提交号）
- 工具链：rustc/cargo 1.96.0、Linux/WSL x86_64；被测构建 `asend-bench 0.1.0`（双方进程同一构建；独立实现未测）
- 重要边界：**本记录只证明两个独立进程的崩溃/重启恢复；不是双机、不是断电耐久、不是独立实现互通。** 按指南双机项记 NOT_RUN，进程崩溃不能直接证明断电耐久。

## 变更文件

- 修改 `crates/asend-core/src/identity.rs`（`EndpointIdentity::save_to_dir/load_from_dir`，私钥文件仅本地 0600，不写日志/证据）
- 修改 `crates/asend-core/src/storage.rs`（`begin_attempt` ACK_WAIT、`mark_unknown` UNKNOWN 状态推进）
- 修改 `crates/asend-bench/Cargo.toml`、`crates/asend-bench/src/main.rs`（`a06-server`/`a06-client` 子进程演练入口、崩溃模式、构建号输出）
- 新增 `crates/asend-bench/tests/a06_fault_recovery.rs`
- 更新 `WORK.md`、`openspec/changes/m0-1-proof-loop/tasks.md`

## 过程说明

本卡先实现演练驱动再写测试，首次运行即通过，未保存"实现前失败测试"的运行记录；这是本卡流程偏差。既有测试仍覆盖了提交前/后崩溃、丢回执、过期、撤权、迟到回执与错误端点负例。

## 复现象（子进程）

演练双方为独立 OS 进程（`asend-bench a06-server` 与 `asend-bench a06-client`），各自独立 SQLite 目录、独立身份目录与绑定文件；重启为结束上一层进程后启动新进程并加载同一 DB/身份/绑定。消息正文不写入日志与证据，轨迹仅含状态、计数、退出码与端点/ID 校验结论。

命令：

```sh
cargo test -p asend-bench --test a06_fault_recovery -- --test-threads=1 --nocapture
```

## 脱敏时间线与失败数据（实测输出）

| 场景 | 服务端退出 | 客户端退出 | 关键结果 |
|---|---|---|---|
| 提交前终止（`crash-before-commit`） | 90 | 6 | `SERVER_CRASH_BEFORE_COMMIT`；客户端 `CLIENT_NO_RECEIPT state=Unknown`；接收库 messages=0 deliveries=0；发送端 QUEUED→ACK_WAIT→UNKNOWN，未标 DELIVERED |
| 提交前终止后重启重投 | 0 | 0 | 原 ID/原目标端点重投：`CLIENT_DELIVERED state=Delivered result=2`；`SERVER_RECEIPT duplicate=false messages=1 deliveries=1`；发送端证据 1 |
| 提交后丢首份回执（`crash-after-commit`） | 91 | 6 | `SERVER_CRASH_AFTER_COMMIT messages=1 deliveries=1`；客户端 Unknown，无成功回执 |
| 重启接收端后原 ID/端点重投 | 0 | 0 | `SERVER_RECEIPT result=2 duplicate=true messages=1 deliveries=1`；`CLIENT_DELIVERED state=Delivered`；收件行仍为 1，证据 1 |
| 过期消息（TTL=1s，created 早于 now 5s） | 3 | 6 | `SERVER_RECEIVE_ERR error=message expired`；无回执；接收库 messages=0 deliveries=0；发送端非 Delivered（Unknown） |
| 接收端撤销客户端绑定 | 4 | 5 | `SERVER_ERROR stage=accept error=peer has no valid binding`；`CLIENT_CONNECT_ERR state=Queued`；无回执、接收行 0、发送端保持 Queued |
| 迟到回执恢复 UNKNOWN | — | — | 发送端 Unknown→正确回执 Delivered；弱证据（result=3）不改写 Delivered（证据数 2 为记录弱证据，状态仍 Delivered）；错误端点回执被拒且状态不变 |

失败数据（保留原始退出码）：服务端 90/91/3/4，客户端 6/5；客户端断连错误为 TLS peer closed（非成功）；上述库计数为 0/1/2 的断言均通过。

## 覆盖

- 提交前终止：无成功回执、无收件行、发送端不标 DELIVERED；重启后同 ID/内容/端点重投成功。
- 提交后丢首份回执：接收端已提交 1 行，发送端 Unknown；重启接收端后原 ID/端点恢复，去重后仍 1 行，发送端获得可核验 Receipt（result=2）并推进 DELIVERED。
- 负例：过期、撤权、迟到回执、错误端点；迟到弱证据不降级强证据；错误端点回执不改变状态。
- 日志与证据脱敏：运行输出不含正文、私钥、口令；身份私钥文件仅留在临时目录并清理。

## 命令与结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 36 通过（a06_fault_recovery 4、delivery 4、business_session 7、pairing 10、wire_codec 10、contract_vectors 1） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `git diff --check` | 不适用 | 非 Git 目录 |

## NOT_RUN 与残余风险

- **双机同局域网验收：NOT_RUN**（无第二台真实电脑；回环/双进程未记作双机）。
- **真实断电耐久：NOT_RUN**（只终止/重启进程；未验证存储控制器、掉电、fsync/介质行为；进程崩溃不等于断电耐久）。
- **独立实现互通：NOT_RUN**（双方均为同一构建，不计独立实现）。
- Windows x64、跨平台时钟回拨/休眠、超过 120 秒配对窗口的长期绑定治理未测。
- A06 未覆盖 M0.2～M0.4（发现/固定群/文件/混载）；`WORK.md` 后续卡保持 NOT_RUN。
- 回退：移除 `a06-server`/`a06-client` 与测试、回退 identity 持久化与 storage 状态推进方法，还原 `Cargo.lock`、`WORK.md`/tasks 勾选。
