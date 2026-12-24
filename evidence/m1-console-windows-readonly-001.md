# Console 只读诊断真实 Windows 实机验证

- 时间：2026-12-24
- 环境：Windows 11 实机运行最新交叉构建 `asend-cli.exe console --data-dir C:\tmp\asend-console-win`，数据目录包含由真实桌面 API 创建的 `messages.db`（有会话表/正常 schema）。
- 权限边界：使用 `attrib +R messages.db` 将数据库标记为只读；执行 console 前后计算 SHA-256。
- 结果：
  - console 退出码 0；
  - 输出 `console messages=0 deliveries=0 receipt_evidence=0`（脱敏元数据，无正文）；
  - 只读文件可读取；
  - 执行前后 `messages.db` SHA-256 相同（`HASH_SAME=True`），未写入或修改数据库。
- 关联：`m1-console-telemetry` 2.3b-local；核心 `open_read_only` 与 CLI console 已改用 SQLite READ_ONLY + query_only。
- 清理：已删除 Windows/WSL 临时目录与进程。
- 限制：仍无远端遥测/账号/策略/权限撤销模型（2.3b-permission）、桌面/移动宿主 UI 与 2.4/3.1 NOT_RUN；WAL 伴随文件未纳入本机只读断言。
