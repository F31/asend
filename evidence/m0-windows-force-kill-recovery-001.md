# Windows 实机强制终止端口释放与重启恢复（1.4b2b2b1）

- 日期：2026-12-24
- 范围：`m0-residual-backlog` 1.4b2b2b1；1.4b2b2b2 真实句柄泄漏/服务控制管理器/电源事件等仍 NOT_RUN
- 环境：Windows 11 x64 笔记本 `10.0.0.142`，交叉编译 `asend-desktop.exe`，数据目录 `C:\asend\desk-b`

## 步骤与结果

脚本 `real-force-kill-b.ps1`（复制到笔记本 `C:\asend\real-force-kill-b.ps1`）：

1. 启动 `serve`（`127.0.0.1:49300`）并 API `runtime/start`（`0.0.0.0:49311`）：
   - `ASEND first_state=running trusted=1 endpoint=4c6cfd646875f61b8fb05d99c39ab41e8e3c5ad9cccf6ed7a27c1b4797cf5212 listen=0.0.0.0:49311`
2. `Stop-Process -Id <serve pid> -Force` 强制终止：
   - `ASEND after_kill_listening_count=0`（`netstat` 中 49311 无 LISTENING）
3. 同数据目录重启 `serve` + API `runtime/start`：
   - `ASEND second_state=running trusted=1 endpoint=4c6cfd646875f61b8fb05d99c39ab41e8e3c5ad9cccf6ed7a27c1b4797cf5212 listen=0.0.0.0:49311`
   - `ASEND second_stopped=stopped`

## 未测项/限制

- 强制终止仅在空闲/无在途连接时测试；未验证写入进行中强制终止后的 DB 一致性、消息状态与恢复。
- 未检查 OS 句柄泄漏/句柄计数、进程句柄继承、服务控制管理器、Windows 电源事件、杀进程时浏览器连接行为。
- 未测多次重复强杀、并发运行实例、锁文件残留或启动时清理。
- ND01/ND02/ND41 完整双机/断电/Windows 验收与其它 M0 残余仍 NOT_RUN。

## 回退

删除 `target/real-force-kill-b.ps1`；清理 `C:\asend\desk-b` 与临时日志；还原 `m0-residual-backlog/tasks.md` 1.4b2b2b1/b2 与 `WORK.md`；删除本证据。
