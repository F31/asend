# UI-01 至 UI-04 首轮桌面重构验证

2026-12-24，Windows x86_64 MSVC，Rust 1.100.1，Node 24.13，Chrome 无头模式。用户授权连续推进。基线为现有未跟踪的 crates/asend-desktop R22 工作树，保留其他工作区改动。设计依据 docs 下 V0.10.2 交互原型与设计 PDF 01–07，详见 ../UI-AUDIT-01.md。没有变更 reference、Rust 业务接口或依赖。

## 实施范围

- UI-01。assets/index.html、app.js、style.css 改为会话列表、可滚动元数据时间线、常驻编辑器及可收起的资料区。搜索和未读筛选保留会话，草稿仅在当前页面内存中保存。未读操作仍由用户触发。目标通过域、主体和唯一有效绑定匹配，名称不参与信任。选择目标后清除旧地址，当前运行时可填充本机身份。
- UI-02。通讯录分区切换。设备、配对、运行时、诊断分开显示。设备选择、接力预览和确认复用原有后端。联系人、群组、助手等缺数据时明确不可用。加号进入配对，未新增扫码识别。
- UI-03。复用原型 SVG 和色值，统一会话行、头像、消息、按钮及弹层。仍在现有三份资源内组织，未替换前端框架。文件、通知、设置尚未逐页复刻。
- UI-04。tests/frontend_contract.mjs 增加行为测试，tests/layout.mjs 使用 Chrome 与合成数据生成截图。tests/snapshot.rs 仅对 Windows 使用 child.kill() 回收测试实例，避免等待 Unix kill。未调整业务断言。

## 复现与验证

1. 原前端契约通过。新增选中会话历史断言先失败（0 条，期望 1），设备切换后运行时面板未隐藏，空库提示断言也先失败。node crates/asend-desktop/tests/frontend_contract.mjs 最终退出 0，覆盖切换、草稿、未读、失效禁发、绑定恢复、空库和数据库错误区分。node --check crates/asend-desktop/assets/app.js 成功。
2. node crates/asend-desktop/tests/layout.mjs 退出 0。需要 Chrome，可设置 CHROME_PATH。仅在 target 创建隔离页面和临时浏览器配置，模拟 10 个会话，每个 32 条元数据。验证视口、栏宽、输入区位置、历史条数和横向溢出。1440×900 栏宽 78/320/278，1180×800 与 1024×768 为 68/283/248，760×700 从列表进入会话并显示底部导航。相应 PNG 按宽度命名。reference.png 为 HTML 原型，difference.png 是 1440 视口像素绝对差，包含演示内容差异，不代表相似度评分。
3. cargo build -p asend-desktop --release --locked --offline 成功。target/release/asend-desktop.exe 为本机 MSVC 产物。live.png 用该程序 serve 和独立空目录在回环地址获取，未使用模拟接口。空目录没有 messages.db，后端仍返回 DB_ERROR，界面仅在明确 db not found 时给出目录提示。无凭据或真实聊天截图。
4. cargo test -p asend-desktop --locked --offline -- --test-threads=1 串行 8/8。基线因 Windows 测试回收阻塞，手动结束本轮子进程后 8/8。一次并行测试 snapshot.rs 的 desktop_send_message_over_loopback_runtimes_with_trust_and_idempotency 自动重试返回 409，串行复测通过，未认定并行稳定。双进程回环与浏览器模拟分开统计。双机、独立实现、移动端设备、扫码、真实多端 UI 操作 NOT_RUN。
5. cargo fmt --all -- --check、cargo check --workspace --locked --offline、cargo tree -p asend-core -e features --offline、git diff --check 退出 0。桌面目录原本未跟踪，另查 HTML ID 唯一。cargo clippy --workspace --all-targets --locked --offline -- -D warnings 退出 101，核心 signals.rs:62、mdns.rs:95、scheduler.rs:721/792/848/912 共六处，未修改。
6. cargo test --workspace --no-fail-fast --locked --offline -- --test-threads=1 退出 101，172 通过、3 失败。CLI tests/node.rs:1006 和 mobile tests/instance.rs:72 清理目录时报 Windows 32 文件占用，core tests/pairing.rs:363 写固定 /tmp/opencode 路径报 Windows 3。未将这些环境相关失败记为桌面功能失败。

## 剩余工作与回退

收件箱仅返回元数据；没有消息正文、头像、会话级公告、附件及群成员的完整投影。发送接口按 operation_id 派生新会话 ID，不能保证连续发送归在同一会话。地址需用户提供。下一卡先核对 D04/D05 允许的历史内容展示和稳定会话关联，再补充会话资料、分类及附件展示。未发布、未提交。回退可运行原有 target/x86_64-pc-windows-gnu/release 版本。源码回退须使用执行前的 R22 工作区备份，仅还原上述三份资源和两份已有测试，移除新增 layout.mjs、本记录及 WORK 追加行，勿对未跟踪目录执行 git clean。
