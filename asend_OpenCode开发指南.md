# asend 技术栈与 OpenCode 开发指南

适用范围为总体设计 V0.10.1、双端交互 V0.10.2、Console V0.2。本文是执行建议，不修改原生协议或发行版本。单独阅读时，文中相对路径以配套启动包的 asend 目录为根。

## 1. 从哪里启动

新项目解压后在 asend 目录启动 opencode。已有项目先在临时目录解压，合并 AGENTS.md 与 WORK.md，保留已有指令、代码和本地修改。复制 reference、.opencode/commands、指南及示例证据，合并换行保护规则，不覆盖原仓库设置。不要在 reference 下启动工程。

在 OpenCode 交互界面中，按顺序输入以下指令。项目命令是提示词，仍需核对实际执行输出。

    /asend-check
    /asend-do A01
    /asend-review A01
    /asend-do A02
    /asend-review A02

如果命令未被当前客户端加载，可直接发送下文或打开 .opencode/commands 对应文件，将参数替换为具体卡号。

> 阅读 AGENTS.md、asend_OpenCode开发指南.md、WORK.md。先做 A00，检查本地仓库是否已经实现相关能力。若静态输入可靠且开发环境可用，连续完成 A01 与 A02，每张卡单独验收并记录。已有完成证据则复核并复用，不重复建工程。不要进入配对、GUI、QUIC 或群组扩展。遇冲突只停受影响项。最后展示实际命令、通过与失败、未执行项、证据和下次启动指令。

## 2. 技术栈与决策状态

| 范围 | 依据和状态 | 给实现者的要求 |
|---|---|---|
| 核心与装配 | D03 K01、K01.1、K01.2，Rust、trait、首轮静态装配 | 单进程优先。按 feature 裁剪。运行时只能在编译能力内启用 |
| 网络与并发 | D03 K05，Tokio | 网络与计时异步。磁盘、哈希与数据库用有界工作队列。先申请字节预算后读取 |
| 原生传输 | D02 P01～P05，T 为 M0.1 基线 | TCP + TLS 1.3 双向身份验证。C 控制和 M 消息在 T 上共享连接，D 文件数据后续独立。不能直接使用三条 TCP 替代 |
| 编码 | D02 P01、contracts/asend.proto、asend.pb、frames.yaml | 4 字节大端长度和 Protobuf。原始 wire 先校验再解码。保留显式零值语义 |
| 本地状态 | D03 K05、contracts/storage.yaml，SQLite 单写、短事务 | 收件与去重同一事务。事务外做网络与文件操作。示例 SQL 不直接转成生产迁移 |
| SDK 和宿主 | D04 Embedded、D03 K16 | 先 Rust SDK。移动系统权限和生命周期由 Kotlin、Swift 接管。FFI 绑定需验证句柄、取消及旧回调 |
| 可选网络路径 | D03、D04 提供方说明 | Quinn / QUIC、Iroh 另建实验，复用相同投递证据。M0.1 不默认启用 |
| 客户端 | D03 K16 与 D05 | Tauri 2 + Vue 3、移动原生 UI、UniFFI 均有候选性质。桌面建议先试 Tauri 2 + Vue 3 + TypeScript。移动先试一套系统的后台恢复与分享 |
| 管理面 | Console V0.2 UI | 建议 Vue 3 + TypeScript + Vite，后端可评估 Rust + Axum。身份、授权、审计和遥测需独立接口设计。不得成为两台设备互传的依赖 |
| Rust 库建议 | 尚未钉版的实施候选 | 可比较 rustls / tokio-rustls、prost、rusqlite。先做证书互验、严格帧校验与崩溃恢复试验，再用 ADR 准入，禁止凭本表直接宣布冻结 |

新工程先记录 rustc、cargo、平台目标、最低支持版本与锁文件策略。应用提交 Cargo.lock，CI 复用同一版本。新增 ADR 至少写问题、候选、验证结果、体积与运行影响、决定及可逆退出。Python 仅承担契约验证等工具职责。

## 3. 最小工程分工

遵循 K01 的四个工作区角色。现有仓库不强制重命名或拆成多个进程。

| 角色 | 阶段与所有权 |
|---|---|
| asend-core | A01 起。protocol 处理纯字节，identity 处理绑定，network 管连接，delivery 管投递，storage 管事务，sdk 暴露命令和事件。模块按卡片逐个增加 |
| asend-cli | A01 起。调用 SDK 演示双方流程，禁止直写数据库或自行签发业务回执 |
| asend-bench | 提供双进程、故障注入和测量。测试开关与测试凭据不得进入正式发布构建 |
| asend-desktop | 保留边界。M0.1 默认构建不依赖 GUI、WebView、智能体或远端 API |

## 4. A00 在本机重验

启动包包含完整只读评审目录。建议从工程根在独立虚拟环境中操作，先查本地工具链及已装依赖。需要安装时使用获准软件源或离线 wheel，避免写系统环境。参考包 README 规定报告路径必须在包外且不存在，每次换新文件名。

    python -m venv .venv
    # Linux / WSL 执行 source .venv/bin/activate
    # Windows PowerShell 执行 .\.venv\Scripts\Activate.ps1
    python -m pip install -r reference/v0.10.1/contracts/requirements.txt
    python -B reference/v0.10.1/verify.py --doctor
    python -B reference/v0.10.1/verify.py --report evidence/normal-001.json
    python -B reference/v0.10.1/verify.py --strict --report evidence/strict-001.json

普通模式试验 CPython 3.12 / 3.13。严格复验采用 CPython 3.12.16、精确依赖、libprotoc 35.1。检查 JSON 的 status、checks、doctor、strict、warnings 与 blockers。doctor 成功仅表示预检通过。普通验证通过但严格环境不符时可做本地开发，标记严格复验待办。原件摘要异常要先恢复正确输入。验证器内含单故障测试。evidence/linux-static.json 是本次制作环境的结果，不代表本机、Windows、Rust 或双机通过。

## 5. M0.1 任务卡

以下卡号为工作拆解，原有协议和测试编号保持不变。每卡先复核上一卡证据，再新增对应范围。

### A00　盘点与复验

检查 git status、已有工作区及依赖、已有测试和冲突。无 Git 或 Cargo 工程时明示现状。运行第 4 节适用命令。列出现有能力、缺口及第一个可执行卡，不主动重签原件。

### A01　干净构建和测试入口

建立或复用最小 Cargo workspace，确保核心与 CLI 不依赖桌面。通过测试加载 contracts/test-vectors/wire.json，检查 12 个 ID 唯一、4 正例与 8 负例可解析。此时只证明样本加载。测试不得期待尚不存在的生产功能成功。

### A02　严格编解码

读 D02 P01、asend.proto、frames.yaml、logical-channels.yaml、protocol-tests.csv。先让真实解码路径因无长度约束或 presence 判定错误而失败，再实现。逐条读取 hex 经真实入口，与 accept 对照，记录每个 ID 的判定和原因。禁止基于样本 ID、固定字节白名单或 accept 分支写生产逻辑。

最小回归覆盖 ping、zero、absent、duplicate、wrong_wire、unknown、reserved、bad_type、credit、twice、uint32、truncated。另测分片输入、连续两帧、零长、超限前不分配、嵌套字段重复与未知字段策略。合法 CREDIT 编码不表示在未协商会话获准使用。正例验证语义，负例无业务副作用。

### A03　首次配对

按 D02 P02 和 contracts/pairing.md 实现专用入口、实际证书身份核对、双方确认、待激活绑定、断开与重连。验证拒绝指纹不符、超时、取消、配对通道业务帧及重启时错误激活。不可关闭证书校验来跑通演示。

### A04　正式业务会话

按 P03 与 transports.yaml 用指定地址重连，同一 T 连接协商 C/M。测试缺必需能力、错误入口、同名异端点及握手中止。未启用的提供方不得监听，严禁静默改投。

### A05　单目标持久收件

按 P04～P05、storage.yaml 和 message-state.yaml 固定投递目标。验证两个独立目录、同 ID 同内容幂等、同键异文冲突、提交之前没有送达回执、提交后回执匹配主体及端点。保存脱敏状态快照及收件数量。

### A06　掉电边界和双机验收

在两个进程先演练，随后在两台真实电脑同一局域网验证。提交前终止不得报告成功。提交后丢掉首份回执，重启接收端，用原 ID 和原端点恢复，收件行仍为一，发送端获得可核验结果。补测过期、撤权、迟到回执和错误端点。记录双方构建号、复现步骤、脱敏时间线和失败数据。没有第二台机器时不得把回环写成双机。进程崩溃不能直接证明断电耐久。

## 6. 每卡复核

按仓库实际包名调整命令。新工程首次建立锁文件后再加 --locked。构建失败先查环境，禁止在报告中省略未安装的工具。

    cargo fmt --all -- --check
    cargo check --workspace --locked
    cargo test --workspace --locked
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo tree -p asend-core -e features
    git diff --check

在已有多端仓库中，先验证目标最小构建，再运行 CI 中平台适用的工作区检查。不要默认打开所有互斥特性。复核时列出任务 ID、规范位置、实际测试命令、退出码、未测平台、负例原因、变更文件和回退动作。仅在证据充分时标记通过。

## 7. 后续排期

1. M0.2 做局域网发现、绑定复用、固定群逐端投递。M0.3 做文件清单、数据完成屏障、提交与恢复。M0.4 做过载、混合流量、撤权与退出。完整 M0 复核对应 A21 和 K10。
2. A06 后可并行开展桌面原型对接。第一条路径为用户主动选择文本、指定可信设备、接收提醒、确认复制。不得自动执行命令或把已送达展示为已复制。特殊接力语义需先核对扩展契约。
3. 移动端优先验证系统分享、后台恢复、通知去重与撤权清理。Console 先验证只读遥测与按域裁剪，后做写操作鉴权、审计和撤权。HTML 模拟账号不可直接接生产。
4. 依附件 24 推进节点运行时、托管及后续扩展，独立验证共识、内容可用性与恢复。协议冻结仍需两套独立实现双向互通。既有 437 项定义不可直接记作实测次数。

## 8. 导航

- 技术输入在 reference/v0.10.1/docs，工程附件优先读 02、12、13、24。只加载任务相关段落。
- 客户端和管理端 UI 放在 reference/ui。主协议和产品组件有独立修订周期。
- OpenCode 项目规则与命令格式参考 [Instructions](https://opencode.ai/docs/instructions/) 和 [Commands](https://opencode.ai/docs/commands/)。
