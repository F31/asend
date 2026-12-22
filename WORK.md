# asend 进度

模板仅描述随附材料。接入已有仓库时以本地代码、CI 和实测证据校正。默认先执行 A00。

| 卡片 | 初始状态 | 证据 |
|---|---|---|
| 设计原件复验 | Linux 静态 PASS | evidence/linux-static.json |
| A00 工程盘点与本机复验 | PASS（严格复验 BLOCKED：Python 3.12.3 vs 3.12.16） | evidence/a00-reverify-001.md、normal-001.json、strict-001.json |
| A01 工程和测试入口 | PASS | evidence/a01-workspace-001.md |
| A02 线格式 | PASS | evidence/a02-wire-001.md |
| A03 双向配对 | PASS | evidence/a03-pairing-001.md |
| A04 业务会话 | PASS | evidence/a04-business-001.md |
| A05 持久收件 | PASS | evidence/a05-delivery-001.md |
| A06 故障恢复与双机（双进程） | PASS | evidence/a06-recovery-001.md |
| A06 双机同局域网验收 | NOT_RUN | 无第二台真实电脑；见 evidence/a06-recovery-001.md |
| A06 真实断电耐久 | NOT_RUN | 仅进程终止/重启；未测断电与介质 |
| M0.2 附近发现/绑定复用/固定群逐端分发 | PASS（本机回环；双机 NOT_RUN） | evidence/m0-2-discovery-group-001.md |
| M0.3 文件清单/块/屏障/提交恢复（核心） | PASS | evidence/m0-3-files-001.md |
| M0.3b 文件帧20～34与D通道接入 | PASS | evidence/m0-3-files-wire-001.md |
| M0.3c 控制面 OFFER/MANIFEST/ACCEPT/COMMIT/SAVED 编排 | PASS | evidence/m0-3-transfer-control-001.md |
| M0.3d 控制面恢复/状态/取消终态保护 | PASS（回环；提前 CANCEL select/错误帧/超时器 NOT_RUN） | evidence/m0-3-transfer-recovery-001.md |
| M0.4 混合负载/过载/撤权退出（核心与回环观察） | PASS | evidence/m0-4-load-001.md |
| M0.4b 额度/撤权/退出接入实际发送路径 | PASS | evidence/m0-4-load-wiring-001.md |
| M0.4c 有界调度队列/DRR/拥塞并发联动 | PASS | evidence/m0-4-scheduler-001.md |
| M0.4d 自动压力采样与调度驱动业务连接 | PASS（C/M驱动；D/群组/定时采样 NOT_RUN） | evidence/m0-4-pressure-driver-001.md |

## 执行记录模板

每次追加日期、任务、提交号或目录状态、工具链、输入修订、变更文件、原始命令和退出码、失败到通过的证据、未测项、证据路径、可逆回退及下一步。结果使用 PASS / FAIL / BLOCKED / NOT_RUN。回环通过且双机未测时分行记录。

## 执行记录

- 2026-12-22 A00：非 Git 目录；CPython 3.12.3、rustc/cargo 1.96.0、libprotoc 35.1。`.venv` 安装 requirements；doctor 退出 0（PASS_WITH_WARNINGS）；普通验证退出 0（checks PASS，仅 Python 补丁版本告警）；严格验证退出 2（BLOCKED：reference versions required）；两级 SHA256SUMS 全部 OK。新增 evidence/normal-001.json、strict-001.json、a00-reverify-001.md；更新 WORK.md 与 openspec A00 任务勾选。未测：严格环境、Windows、Rust 构建、双机、产品实机。回退：删除 .venv 与新增 evidence。下一步：A01。

- 2026-12-22 A01：非 Git 目录；建立最小 Cargo workspace（asend-core/asend-cli/asend-bench），仅测试依赖 serde/serde_json（ADR-001）；wire.json 加载测试 12 ID/4 正/8 负通过；fmt、check、test、clippy 均退出 0；cargo tree 显示核心运行期无依赖。新增 Cargo.toml、Cargo.lock、crates/**、docs/adr/ADR-001、evidence/a01-workspace-001.md；更新 WORK.md 与 tasks.md。未测：严格 Python、Windows、产品行为、双机。回退：删除新增 Cargo 工程与 ADR。下一步：A02。

- 2026-12-22 A02：先写 wire_codec 测试失败（缺失 protocol，退出 101），实现严格长度前缀/原始 wire 预检/Ping 与 CREDIT 解码/FrameStream；wire.json 12 条逐条对照通过，另测分片、连续帧、零长、超限、截断、保留号、重复、wire 不符、uint32 越界、未知字段策略；cargo fmt/check/test/clippy 均退出 0（11 测试通过）。已知限制：其余已知帧类型暂返回 UnsupportedFrameType。新增 protocol/mod.rs、tests/wire_codec.rs、evidence/a02-wire-001.md；更新 WORK.md 与 tasks.md。未测：其余帧消息体、网络/SQLite/配对/双机。回退：删除 protocol 模块与测试并还原勾选。下一步：A03。

- 2026-12-22 A03：按 ADR-002 引入 tokio/rustls/tokio-rustls/rcgen/x509-parser/sha2/getrandom/time/serde；实现 identity（P02 证书条件、SPKI pin、TLS1.3 双向校验、禁恢复/早期数据/TLS1.2）与 pairing（PairCode、Frame50/51 状态机、窗口、待激活绑定 JSON 持久化、真实回环 TLS 配对与固定指纹重连）。先写 pairing 测试失败（缺模块/编码），修正帧长断言与 nonce 视角后通过；负向覆盖指纹不符、过期、撤销、错误 profile、重放/错序/nonce、业务帧、超时、取消、重启待激活错误激活、换钥/主体冲突。cargo fmt/check/test/clippy 均退出 0（21 测试）。未测：配对窗口接入 accept 入口、真实 HELLO/AGREE 激活、Windows、双机、A04+。回退：移除 identity/pairing 模块与依赖变更并还原勾选。下一步：A04。

- 2026-12-22 A04：先写 business_session 测试失败（缺 business 模块），实现 Hello/Agree/Envelope 严格编解码、能力注册与协商（13 项含 3 封存、两项基础、依赖裁剪、required 校验、max_control 取小）、asend/1 指定地址重连、TLS 业务会话 HELLO/AGREE 与 PING 自动 PONG、C/M 同 T 连接、同名异端点/缺能力/错误 ALPN/先发 PING/握手中止/提供方禁用拒绝，AGREE 成功才激活待激活绑定。修正测试能力列表预期与 Pong 解码分支后通过；cargo fmt/check/test/clippy 均退出 0（28 测试）。未测：发现、群/文件、SQLite、真实 10 秒超时等待、Windows、双机。回退：移除 business 模块与测试并还原协议/勾选。下一步：A05。

- 2026-12-22 A05：按 ADR-003 引入 rusqlite(bundled)，实现 MessageStore（SQLite WAL+FULL、BEGIN IMMEDIATE、messages/deliveries/receipt_evidence、发送快照固定目标、接收去重与收件同事务、提交后回执、Receipt 端点/主体匹配、幂等/同键异文冲突、P05.1 时间与 P04 字段校验、脱敏快照）与 Frame 11 Receipt 编解码；新增 delivery 测试覆盖两独立目录、提交被锁失败无回执、同 ID 同内容幂等、同键异文冲突、错误端点/主体回执、送达后重投唯一收件行、回环业务发送+丢回执重试。先写测试失败（缺 storage/Receipt），修正类型与 clippy 后通过；cargo fmt/check/test/clippy 均退出 0（32 测试）。未测：P05.3 完整状态机/UNKNOWN 未决、断电耐久、Windows、双机、固定群。回退：移除 storage/测试/Receipt/rusqlite 并还原勾选。下一步：A06。

- 2026-12-22 A06：新增 asend-bench a06-server/a06-client 子进程演练与崩溃模式（提交前 exit 90、提交后丢回执 exit 91）、身份本地保存/加载（0600）、storage begin_attempt/mark_unknown；a06_fault_recovery 4 测试通过：提交前终止无成功回执/无行、重启重投成功、提交后丢回执重启去重单行并获回执 DELIVERED、过期/撤权拒绝无行、迟到回执恢复 UNKNOWN、弱证据不降级、错误端点拒绝。cargo fmt/check/test/clippy 均退出 0（36 测试）。**双机同局域网验收 NOT_RUN（无第二台机器），真实断电耐久 NOT_RUN，独立实现互通 NOT_RUN；回环/双进程未写成双机。** 本卡首次测试即通过，未保留实现前失败记录（流程偏差）。回退：移除 bench 模式/测试与 identity/storage 增补。下一步：A06 双机验收待环境；本地可按 M0.2 发现与固定群继续（未获授权前不推进）。

- 2026-12-22 M0.2：先写 discovery/group 测试失败（缺模块），实现 discovery（ASND v01/Probe 严格报文、UDP probe_once/respond_once、5 秒窗口、90 秒缓存、同 alias 不合并）、group（FixedGroup 校验、陌生/错目标/版本/能力拒绝、group_v1、逐端分发与回执、offline/failed 分列）与 storage prepare_group_outbound（BEGIN IMMEDIATE 内配额检查，满额无部分预留、同键幂等、异文冲突）。同名不同端点经发现候选连接时由绑定 pin 拒绝，真实候选收件成功。修正测试消息 ID 与 clippy 后 fmt/check/test/clippy 均退出 0（41 测试）。双机验收仍 NOT_RUN，未测持续发现/限流/mDNS、群持久化/撤权/展示排序、并发调度与 M0.3/M0.4。回退：移除 discovery/group/测试与 storage 配额增补。下一步：M0.3 文件目录清单/块/完成屏障/提交恢复（或先补双机验收环境）。

- 2026-12-22 M0.3 核心：按 ADR-004 引入 blake3，先写 m0_3_files 测试失败（缺 files 模块），实现 FileManifest（路径/根/顺序/父目录/块长/总量校验、manifest_id 与 final_digest/BLOCK BLAKE3）、FileManager（LIST→ARMED→WRITING→READY→COMMITTING→SAVED/PAUSED/FAILED/PARTIAL，块对齐/重复幂等/异文 ID_CONFLICT/摘要错误暂停/完成屏障、暂存 fsync+SQLite confirmed_end、提交意图与原子 rename、改名前后崩溃与丢失 SAVED 对账、resume 新代次与检查点区间、目标已存在不覆盖）。修正空文件占位与 clippy 后 fmt/check/test/clippy 均退出 0（45 测试）。未测/未接入：Frame 20～34 与 asend-data/1 D 通道、票据过期/三失败/BUSY、超时器、取消矩阵、NFC/K06、M0.4、双机/断电/Windows。回退：移除 files/测试/blake3/ADR 并还原勾选。下一步：M0.3 网络帧与 D 通道接入（或补双机验收）。

- 2026-12-22 M0.3b：协议新增 Frame 20～34 文件消息严格 schema/编解码（含 Manifest 嵌套 Entry 递归校验）与带限长帧入口；identity 增 DATA_ALPN；FileManager 增票据签发/60 秒过期/一次性消费/三失败作废；新增 DataChannel（asend-data/1 TLS、4MiB+1024 帧、OPEN 首帧与票据消费、BLOCK 写入、DATA_END 完成）。m0_3_files_wire 2 测试通过：15 种文件帧往返/嵌套负例；D 通道 70,000 字节块端到端写盘→READY→提交发布、票据重放拒绝、过期票据、失败后有效票据仍可用、非 OPEN 首帧拒绝。cargo fmt/check/test/clippy 均退出 0（47 测试）。本卡测试首次即通过，未保留实现前失败记录（流程偏差）。未测：控制面在 asend/1 上的端到端编排、RESUME/STATUS/CANCEL 竞争与超时器、D 背压槽位、双机/断电/Windows/NFC。回退：移除协议文件帧/票据/DataChannel 与测试并还原勾选。下一步：M0.3c 控制面编排（OFFER/MANIFEST/ACCEPT/COMMIT/SAVED/STATUS/RESUME 经业务连接）或补双机验收。

- 2026-12-22 M0.3c：新增 transfer 模块实现 send_file_transfer/receive_file_transfer 端到端：业务 asend/1 上 Offer、Manifest 分页（50 条/页）、Accept（epoch/ticket）；D 通道 asend-data/1 OPEN/BLOCK/DATA_END；DataReady 屏障；Commit/SAVED 四字段校验与原子发布。测试 10,000 字节文件（4096 块，3 块）回环传输成功，输出逐字节一致、接收状态 SAVED、双方 echo 相等；cargo fmt/check/test/clippy 均退出 0（48 测试）。本卡测试首次即通过（流程偏差）。未测/未接入：控制面 RESUME/STATUS/CANCEL/REJECT/STATE、错误帧回执、超时/断开 PAUSED 自动迁移、Manifest 字节预算分页、D 背压槽位、双机/断电/Windows/NFC/K06。回退：删除 transfer 模块与测试并还原勾选。下一步：M0.3d 控制面恢复/状态/取消与错误帧，或补双机验收。

- 2026-12-22 M0.3d：FileManager 增 pause_on_disconnect/cancel/reject 与状态名；transfer 增 resume_file_transfer 与接收端 DATA 断开→PAUSED→等待 RESUME/STATUS/CANCEL 循环、ResumeState 区间行+末标记、accept_resume 新代次票据、过时 epoch 回 STATE(STALE_EPOCH)、SAVED 后 Status/Cancel/Resume 回原 Saved。测试：10,000 字节文件首块后断 D → STATUS PAUSED → 过时 RESUME STALE_EPOCH → 合法 RESUME 新代次只补缺失块 → SAVED 输出一致；SAVED 后 STATUS/CANCEL 终态不回退；WRITING 暂停/取消/终态提交拒绝/REJECT 守卫。cargo fmt/check/test/clippy 均退出 0（50 测试）。未测/未实现：等待 D 时并发 CANCEL/REJECT select、Reject/错误 STATE 帧发送、60s 超时器、同 resume_id 重放、并发 RESUME BUSY、票据三次失败关闭 D、D 背压、SOURCE_CHANGED、双机/断电/Windows/NFC/M0.4。回退：回退 files/transfer 增补并还原勾选。下一步：M0.4 混合负载/过载/撤权退出，或补双机验收。

- 2026-12-22 M0.4 核心：新增 load 模块（CongestionController K05.5 三窗晋升/十窗恢复/并发减半/L0 逐步恢复/force L4 ST15；NodeBudget 控制 256/256KiB、应用 512/2MiB 与单端点 64/256KiB、文件槽 Tx/Rx 各4×4MiB、清单 2MiB、RAII 无部分预留；RevocationGate；ShutdownController STOPPING/STOPPED 与未完成转 PAUSED）。m0_4_load 4 测试通过；混合回环观察 20 消息+5 控制+5 文件块失败0，p50/p95/p99=3700/4321/5901us，控制 p99=861us，撤权后授权写0，峰值应用1项/64B、控制1项、文件槽1，停发8us。fmt/check/test/clippy 均退出0（54测试）。未测/未接入：实时调度器采样与自动 L1～L4、全局发送路径撤权门、进程退出接入、真实字节/RSS 统计、DRR 公平、正式 10GB/10000/3轮双机基准、断电/Windows/NFC/独立实现。回退：删除 load 模块与测试并还原勾选。下一步：接入实时调度与正式基准，或先补双机验收。

- 2026-12-22 M0.4b：新增 LoadControl 统一 budget/congestion/revocation/shutdown 与 peak_snapshot；BusinessConnection::attach_load 后 send 检查生命周期/按目标撤权/预留 release 应用或控制额度；DataChannel::attach_load 后 Block 检查生命周期/目标撤权/Tx 文件槽额度；FileError/BusinessError 增 Load 变体。混合回环改用真实发送路径，首轮 peak_app_items=0 发现峰值统计遗漏并修复；实测 20 消息+5 控制+5 文件块失败0，p50/p95/p99=2727/3009/3206us，控制 p99=360us，撤权后授权写0、停发3us、峰值应用1项/111B、控制1项、文件槽1；业务目标撤权后 Envelope 返回 Load(Revoked)，退出后新 Envelope Load(Busy)，finish 后 Stopped。fmt/check/test/clippy 均退出0（54测试）。未实现/未测：拥塞自动调度与统一队列/DRR、进程信号/句柄回收、真实RSS/慢消费者/公平、正式10GB/10000/3轮双机基准、断电/Windows/NFC/K06、群分发撤权全路径、M0复核。回退：回退 LoadControl 注入与峰值/错误变体、测试改动并还原勾选。下一步：实时调度队列（拥塞驱动并发与P0预留）或正式基准/双机验收。

- 2026-12-22 M0.4c：新增 TrafficScheduler（P0 优先+16 连续突发上限；P1～P4 DRR 权重 8/4/2/1 基础量子 4KiB 与赤字；同优先级端点轮转；in-flight 受 LoadControl 拥塞并发限制；submit 预留额度/complete 释放；按目标撤权清队列并归还额度；退出拒绝新普通提交、pause_queued_on_shutdown 转暂停归还额度、检查点后 finish；QueueStats/peak_budget）与 NodeBudget raw acquire/release 供队列持有。m0_4_scheduler 4 测试通过：P0 burst 16+1；DRR 首轮 8/4/2/1；A/B/A/B；L2 并发 8→4 限制批次；64 项上限无部分预留、撤权按目标清队列、退出暂停与额度归零。fmt/check/test/clippy 均退出0（58测试）。未接入实时发送循环/自动压力采样/每端点额度队列/DRR 借用/进程信号退出/真实RSS/慢消费者/正式10GB/10000/3轮双机/断电/Windows/NFC/K06/M0复核。回退：移除 scheduler/测试与 load acquire-release 增补并还原勾选。下一步：把调度器接入连接读写循环并自动采样压力，或启动 M0 复核/双机验收。

- 2026-12-22 M0.4d：scheduler 增加可选 Message 负载/queued_at、queued bytes 跟踪、submit_*_message 与 sample_pressure（控制/应用/端点占用、字节、在途、最老等待→U→observe_pressure）；NodeBudget 增 max_endpoint_usage；新增 driver::pump_business_once 将调度批次实际写 BusinessConnection（发送前复检生命周期/撤权、完成后 complete 释放、批后采样）。测试：64×4096 单端点 3 窗自动升 L4 且并发 8→4，清空 10 窗降 L3、20 窗降 L2；4000ms 最老等待 3 窗升 L4；真实业务连接 pump 发送 2 项（PING 先于 Envelope）并收 Pong/Receipt，目标撤权项未发送，额度归零峰值≥1；退出暂停剩余 1 项不发，checkpoint 后 Stopped。fmt/check/test/clippy 均退出0（60测试）。首轮失败为测试顺序与三窗调用缺一，修正后通过（流程偏差）。未测/未接：DataChannel/群组/文件控制面调度自动泵送、接收读写双工循环、周期定时采样、每端点额度队列/DRR借用/超时回收、进程信号/句柄、真实RSS/慢消费者、正式基准/双机/断电/Windows/NFC/K06/M0复核。回退：回退 load/scheduler 增补、移除 driver 与测试并还原勾选。下一步：把 D 通道与文件/群组发送纳入调度驱动并加周期采样，或启动 M0 复核/双机验收。
