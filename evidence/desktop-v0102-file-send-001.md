# 桌面文件发送接口与发送表单

- 时间：2026-12-24
- 变更：
  - 新增 `POST /api/v1/files/send`：
    - 请求字段严格为 `operation_id/local_domain/local_peer/conversation_id/addr/data_addr/target_domain/target_peer/target_endpoint/path`；
    - 写权限/Origin/令牌复核；目标端点需为 Active 绑定；会话需为本地与目标主体的直接会话；本机路径需为普通文件且名称 UTF-8；
    - 仅读取本机文件元数据并构建 `FileManifest`，复用核心 `connect_business` + `send_file_transfer`（TLS 控制 + D 数据通道），不新增协议/依赖；
    - `desktop-files.json` 扩展 `send` 操作记录：保存请求哈希、transfer_id、最终摘要、代次、时间；同 operation_id 同请求幂等重放，不同请求返回 409 `OPERATION_CONFLICT`；
    - 成功返回 `state=SAVED`、最终摘要与代次；不存储/回显本地路径。
  - 前端文件中心新增“发送文件”面板：本机文件路径、对端控制地址、对端数据地址；目标参与者与 Active 端点从当前会话详情推导，本机主体回退到发送页本地域/端身份设置。
  - 前端契约新增文件发送请求体/目标端点/保存状态断言。
- 测试：
  - 桌面双运行时回环测试新增：API 发送文件到另一桌面运行时并落盘逐字节一致；同 operation_id 重放返回相同 transfer_id；不同 path 同操作键返回 409 OPERATION_CONFLICT；
  - 全量 `cargo test --workspace --locked` **189 passed**；fmt/check/clippy、真实 Chrome 四视口 layout、OpenSpec strict 126/126 通过；Windows release exe 重新构建通过。
- 未完成/限制：
  - 发送入口接受主机本机文件路径，不是浏览器文件内容上传；浏览器 file picker 仍保持“仅本地预览不上传”；
  - 发送方本机 `files.sqlite` 不登记 outgoing 发送任务（仅对端接收任务可投影），文件中心暂不显示 outgoing 记录；
  - 真实 Windows 桌面发送 API、第二台物理设备、Windows 接收端、专用文件事件日志仍 NOT_RUN；
  - 观察记录：全工作区并发运行曾偶发环回 TLS 连接在资源引用后新建连接时对端 EOF（单测及重跑通过），测试已保留运行时诊断输出；未归因为产品缺陷，后续需在真实多机环境复核。


## 发送方 outgoing 任务登记与运行时握手竞态修复（2026-12-24 追加）

- 核心新增 `FileManager::record_outgoing_saved`：校验 transfer_id/非零 conversation_id，复用 `create_offer` 与预关联表，将发送方本地任务置为 `SAVED`、写入最终摘要/commit 阶段、文件 confirmed_end=size、登记 conversation_id。
- `POST /api/v1/files/send` 成功后登记发送方 `files.sqlite`；发送方 `/api/v1/files` 可见 outgoing `SAVED` 任务（`saved_evidence=true`、conversation_id 正确），不再只在对端可查。
- 修复桌面 `run_runtime_host` 真实竞态：原 `select!` 把 `runtime.accept_one` 与 `connections.join_next()` 并置，旧连接回收就绪时会取消正在握手的新连接，导致对端 TLS EOF；改为每轮非阻塞 `try_join_next()` 回收已完成连接，`select!` 仅保留停止与 accept，停止时取消握手属于预期关闭。此前偶发环回 EOF 由此解释并修复。
- 新增核心测试覆盖 outgoing `SAVED` 摘要证据/conversation；桌面回环测试增加发送方 `/api/v1/files` outgoing 断言。
- 验证：全量 **190 passed**；fmt/check/clippy、OpenSpec strict 126/126 通过；Windows release exe 重新构建。
