# 项目工程档案：asend

## 1. 项目概况
- 一句话目标：面向人、智能体、设备、应用的自适应通信系统；默认局域网、无服务器/无模型运行，跨网按授权选路，给出可核实的投递结果。
- 当前阶段：工程周期④评审重构 → ②协议定稿（V0.9.4 标准互操作评审稿 / asend/1 1.1-r2 未冻结，2026-12-21）；M0 原型可开工，尚无实机互通。
- 最后更新时间：2026-12-21（V0.9.4 评审）。

## 2. 技术栈与版本
- 语言/运行时：Rust、Tokio；Windows x64 为 M0 首个支持目标。
- 加密/传输：TCP + rustls，TLS 1.3 双向证书；M0 单张自签 X.509 v3 Ed25519 证书（RFC 8410）；ALPN `asend/1`、`asend-pair/1`、`asend-data/1`。
- 编码：Protobuf 控制帧（4 字节大端长度前缀）、文件有界二进制块；摘要 BLAKE3-256。
- 存储：SQLite（rusqlite），单写短事务，WAL；文件名 `asend-core/asend-cli/asend-desktop/asend-bench`（M0 四个 crate）。
- 权威契约源（V0.9.4 实物已随包）：`contracts/asend.proto` + `asend.pb`、`frames.yaml`、`transfer.yaml`、`performance.yaml`、`storage.yaml`、`capabilities.yaml`、`traffic.yaml`、`logical-channels.yaml`、`adaptive.yaml`、`matrix.csv`、`protocol-tests.csv`、`test-index.csv`（206 项）、`execution-ledger.csv`（206 行全 DEFINED）、`execution.yaml`、`interop.yaml`、`interop-model.json`、`interop-live.csv`（IO01～18）、`performance-lab.yaml`（PERF-17～23）、`quota.yaml`、`focus.yaml`、`toolchain.json`、`baseline.json`+`baseline-map.json`；`docs/` 下五册（D01～D05）Markdown+Word 同源双份，根目录合订 PDF。
- 验证脚本：`verify.py`（15 条 PASS）+ `contracts/check.py` + `contracts/negative.py`（10 个单故障 DETECTED）+ `tools/quota-check.py`、`tools/wire-check.py`、`tools/audit-runs.py`、`tools/replay.py`。2026-12-21 实测：原件 SHA256SUMS 全 OK、negative.py 全过；**原件 verify.py 因硬锁 `toolchain.json` 的 Python 3.12（本机 3.13.14）直接失败**，改在临时副本改 toolchain 并重签摘要后 15 条全 PASS——契约本身无漂移，但工具链锁死导致跨平台复现门槛。
- 加密：M0 单张自签 X.509 v3 Ed25519 证书（RFC 8410），ALPN `asend/1`、`asend-pair/1`、`asend-data/1`；Q 试验 ALPN `asend-lab/q1`、`asend-lab/q2`、`asend-lab-pair/q1`。
- 待核实：Slint（优先验证）vs Tauri 2 vs Win32 最小样机；Quinn/Iroh 仅独立实验；所有 PERF 与 186 个测试均为"未测/待实测"。

## 3. 架构决策记录（ADR）
- ADR-01 通信路径：局域网优先直连，异地按授权选路；基础包不含公网辅助/中继初始化。（状态：已采纳）
- ADR-02 运行形态：基础客户端独立运行（单进程核心），协调/管理/联邦服务独立部署、按需启用。（状态：已采纳）
- ADR-03 高并发：Rust+Tokio，控制/交互/文件分队列限额，按字节许可后才预读；不做逐包确认，可靠性交给 TCP/QUIC 与内核业务确认。（状态：已采纳）
- ADR-04 协议主版本：asend/1 候选次要版本 1.1（`major=1, minor=1`），不宣称兼容 1.0 原型；旧原型不具备本版配置时明确拒绝。（状态：已采纳）
- ADR-05 文件提交：M0 仅受支持本地 NTFS，同卷无覆盖改名；SAVED 指完成受支持保存流程与进程崩溃恢复，不保证任意存储控制器突然断电。（状态：已采纳）
- ADR-06 排期：M0 先交付配对/文本/固定群/文件/受限选路；M1a SDK；M1b 委托；M2 跨网；M3 网关服务；M4 联邦；M5 研究。（状态：已采纳）
- ADR-07 三逻辑通道（V0.9.1）：所有构建按 C/M/D 归类业务帧，T 与 q1 共享物理流（C+M 同流，D 独立），q2 为独立 ALPN 试验（C=流0，M=客户端2/服务端3，D=6+4n/7+4n，不自动回退）。（状态：已采纳；被否备选：按各自 ACTIVE 先后决定同向竞争——已移除，改用端点 ID 字节序）
- ADR-08 提供方不竞速：不并发竞速 T 与 Q，Q 3 秒无响应且未发业务时允许一次 T 回退（routing-policy.yaml：pre_business_timeout_ms=3000, max_fallbacks=1）。（状态：已采纳）
- ADR-09 费用处理：费用上限为 Requirements 硬条件，费用软权重按 K04 固定权重计算，**不增加独立 cost 偏好模式**（A07/K02/K04 一致）。（状态：已采纳）
- ADR-10 无通用远端消息查询：r2 没有通用远端消息 STATUS；等级 3 持久文本允许原 ID/端点/内容重投由接收端去重；仅文件有 STATUS。（状态：已采纳）
- ADR-11 历史保存与当前健康分离：SAVED 仅证历史保存；文件当前健康由接收方本机核验（UNKNOWN/HEALTHY/MISSING/CORRUPTED），不上传。（状态：已采纳）
- ADR-12 开放标准边界（V0.9.4）：MCP/A2A/ANP 为三个**互不依赖、默认关闭**的可拆卸适配器，`bridge=false`、原生 P12 不声明透明桥接、ACP 归宿主；外部证据（入口接受/Task 完成/Artifact）不得提升为原生 RECEIPT 或 SAVED；声明分角色、版本、对端、已测操作与限制，未实测标"设计候选"。（状态：已采纳；经官方规范核对：A2A 1.0.0 的 messageId 幂等确为 MAY、ANP 1.2 P3 确无设备级回执/E2EE、MCP 2026-07-28 版本属实——文档边界判断正确）
- ADR-13 定义与执行分账（V0.9.4）：206 项测试定义 + 18 项 IO 现场用例与执行台账分离；包内 `execution-ledger.csv`/`interop-live.csv` 初始全 DEFINED，真实执行记录走包外 `interop-run-template.csv`；`verify.py` 冻结包内初始状态为 DEFINED。状态机 DEFINED→IMPLEMENTED→READY→RUNNING→PASSED/FAILED/BLOCKED/SKIPPED，失败不得改记跳过。（状态：已采纳）
- ADR-14 验证工具链锁定（V0.9.4）：`toolchain.json` 锁 CPython 3.12 + 9 个精确包版本 + libprotoc 35.1，跨 Linux CI / Windows 本机一致；工具不匹配先标环境差异，不直接宣告协议变化。（状态：已采纳；风险：锁死小版本导致本机 3.13 无法直接复现验证）

## 4. 模块清单与进度
| 模块 | 状态 | 说明 |
|---|---|---|
| 五册设计文档（D01～D05，V0.9.4） | 评审稿 | 2026-12-21；D01 A00–A23 / D02 P01–P15+附录1–5 / D03 K01–K19 / D04 01–25 / D05 01–29；新增 11_开放标准互操作与验证.md |
| 契约包 contracts/（V0.9.4，含 interop/quota/execution 等新增） | 已随包、**静态校验全过（副本）** | 2026-12-21：原件 SHA256SUMS OK、negative.py 10 单故障 DETECTED；原件 verify.py 因 Python 版本锁失败，副本绕过后 15 条 PASS |
| asend-core（core/protocol/network/adaptive/sdk） | 未开始（文档约束） | 逻辑模块先以 Rust 接口约束，单进程；M0 四个 crate |
| M0 样机 | 未开始 | 首个切片：两台 Windows x64 配对、持久文本、目录互传、断线恢复；186 项测试均未实测 |

## 5. 接口约定
- 分帧：4 字节无符号大端 N + proto3 Frame{1 type, 2 body}；控制/配对 N 1～65,536，AGREE 后取较小；数据通道仅 OPEN 后 BLOCK 可至 4 MiB+1,024。
- 严格解析（P01）：所有单值以 optional 生成、必须出现（含零）；已知单值重复拒绝；repeated 升序去重；字段号 0、超 29 位、190–199、19000–19999 禁止；未知有效字段按 wire 0/1/2/5 跳过。
- 协商：HELLO/AGREE；能力名 1～48 字节 `[a-z0-9_]`，每表 ≤32 项，字节升序；握手各步 10 秒；同对端交叉拨号保留 endpoint_id 字节较小者（P03.3）。
- 能力注册（P12，13 项）：M0 = envelope / durable_receipt / group_v1 / route_epoch / file_v1；M1a = entity_v1 / request_v1 / event_v1 / resource_ref_v1 / stream_v1；封存 = identity_binding / group_admin_v1 / mailbox_v1。
- 公共操作（D04-04 / operations.json，12 项）：discover、describe(M1a)、send、query_status、offer_files、request(M1a)、open_stream(M1a)、publish(M1a)、subscribe(M1a)、bind_context(M1a)、list_messages(M1a)、mark_read(M1a)。
- 文件状态机（transfer.yaml，32 帧）：20 OFFER→21 MANIFEST→22 ACCEPT→24 OPEN→25 BLOCK→32 DATA_END→33 DATA_READY→28 COMMIT→29 SAVED；26 RESUME(resume_id)/27 RESUME_STATE；30 CANCEL/31 STATUS/34 STATE；终态 SAVED/CANCELLED/REJECTED/FAILED/PARTIAL。
- 投递状态机（message-state.yaml）：QUEUED/WAIT/SENDING/ACK_WAIT/UNKNOWN，终态 DELIVERED/ACCEPTED/REJECTED/EXPIRED/CANCELLED/FAILED/LOCAL_WRITE；UNKNOWN 到期只停发；终态不可回退。
- 队列与拥塞（traffic.yaml，K05）：每目标 1 万项、全局正文 128 MiB、总投递记录 5 万条、控制预留 256 项/256 KiB、DRR 权重 8/4/2/1 量子 4 KiB；拥塞 L0–L4 阈值 0/40/60/80/95%，连续 3 窗升、10 窗降、迟滞 10 个百分点；熔断 5 次/30 秒；重试 1–60 秒 + BUSY 100–60000 ms 钳制。
- 三逻辑通道（logical-channels.yaml）：C=1,2,4,5,6,11,20–23,26–31,33,34,43,46；M=10,42,44,45；D=24,25,32；P=50,51；帧 3 BIND 恒 DENY。
- 性能唯一数值源：`performance.yaml`（PERF-01～16，K09 按其生成）+ `performance-lab.yaml`（PERF-17～23 候选，K09.5 单列，未实测）。
- 开放标准适配（V0.9.4，默认关闭）：MCP 2026-07-28 stdio 五工具（discover_peers/send_message/list_inbox/offer_file/get_delivery_status）；A2A 1.0.0 仅出站 HTTPS JSON-RPC（SendMessage/GetTask/CancelTask/Artifact，不注册为执行者）；ANP 1.2 仅出站 P3 direct.send（P4～P9 不声明）；ACP 归宿主。IO01～18 现场用例全部 DEFINED。
- 容量口径（V0.9.4 K05.17）：每端点 10,000 活跃投递、节点 50,000、节点唯一正文 134,217,728 B（128 MiB）；32 KiB 正文时第 4096 条即占满正文预算，先于 1 万条项数上限——上版口径交叠已关闭。

## 6. 已知风险
- 契约包已随包且静态校验全过（V0.7 的"契约包缺失"风险关闭）；但**全部 186 项测试仍为未测/待实测**，静态 PASS ≠ 实机互通。
- asend.proto 各 message 的 `reserved 190 to 199` 与 D02 P01"190～199 与 19000～19999 禁止"只覆盖其一（19000–19999 未在 proto 声明，靠解析器硬编码）；frame type 无 enum，未知类型靠运行时表拒绝。
- K05.3 的"每目标端点 1 万项 × 总记录 5 万条 × 全局正文 128 MiB"口径交叠：单条 32 KiB 上限 × 1 万 = 312 MiB，正文预算先到上限；建议明确"每目标 1 万项"与全局字节的先后关系（文档说先到者生效，但 10,000×32KiB 场景下每目标项数几乎不可达）。
- K05.14 共享连接单写入者（T/q1 的 C 与 M 同流）无法抢占已写出的半帧，控制等待以留额缓解而非根治；K05.15 明确以实测判定，尚无数据。
- q2 依赖 RFC 9000 流号分配与"两个并发单向流名额"；客户端/服务端各自预留 M 流（2/3）意味着每连接至少 1 个未使用的单向流名额，资源开销需实测。
- `verify.py` 里 `asend.pb` 描述符由 grpcio-tools 1.86.1 编译比对——工具链版本变化会导致描述符字节漂移，需视为可重建产物。
- PERF-16 跨网成功率 ≥99% 的分母（预登记合规场景）在 matrix.csv/S07 中未量化到样本数，K09.1 才有"每类至少 100 次"。
- 消息级队列"每目标 1 万项 + 总 5 万条"与"全局正文 128 MiB"并存时，17 条 32KiB 消息即占满正文预算而不触发项数上限——需在验收中标明先到者生效的实测。
- 186 项测试定义（37 S + 46 PT + 30 组件 + 15 ST + 16 承载 + 24 AQ + 18 CH）与实际执行次数脱节（README 明说"索引条数不代表执行次数"），易被误读为覆盖度。

## 7. 待办
- 按 V0.9.4 评审结论修 3 处：①`toolchain.json` 硬锁 3.12 改为"主版本 + 环境差异降级"，避免 Windows 3.13/3.14 无法复现 verify.py；②K05.20 的 bridge_map 主键 `connector, delivery` 与"外部调用不产生原生投递行"语义张力需澄清 delivery 取值；③D02 P15 表"A2A Message→不能推断存在可查询任务"与 A2A 规范一致，但 IO06 断言"无虚拟任务"需在 interop-live.csv 加"Message 不携带 taskId 的判定"验收字段。
- 拿到三个适配器的真实外部实现后跑 IO01～18，结果写包外运行表，不回填包内 DEFINED 台账。
- 开工 M0 前先落实 D03 02_开发实施与智能体协作指南的 5 步，首条闭环：严格解码→配对→T 控制→单目标持久收件。
- 跑独立双实现互通前，先完成 S01–S05、S17、S24、S27–S36 的 M0 适用项（A21）。
- 用 K09.3 的 S02 弱网模板拿到第一组真实 T/Q 对照数据，再谈 Q 晋升。
- 实测 K05.17 容量边界：32 KiB 时第 4096 条正文满、1 KiB 时第 10001 条项数满。
