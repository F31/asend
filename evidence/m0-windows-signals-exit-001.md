# M0 Windows 11 实机退出码与 Ctrl+C 优雅停止（1.4b2b1）

- 日期：2026-12-24
- 范围：`m0-residual-backlog` 1.4b2b1；1.4b2b2 真实句柄/强制终止/服务管理器等仍 NOT_RUN
- 环境：Windows 11 x64 Intel 笔记本 `10.0.0.142`，运行交叉编译的 `C:\asend\asend-cli.exe`

## 验证结果

| 命令/动作 | 实机输出 | 退出码 |
|---|---|---|
| `asend-cli.exe node --unknown` | `missing value for --unknown` + `usage: asend-cli node ...` | `2` |
| `asend-cli.exe node --data-dir C:\asend\data-b2 --domain 8181... --peer 8282... --listen 127.0.0.1:0`，ready 后 Ctrl+C | `asend-node draining connections`、`asend-node stopped paused_unfinished=0 checkpoint_saved=true timed_out=false` | `130` |

## 说明/限制

- Ctrl+C 首次按下时终端反馈不明显，但随后输出 draining/stopped 并回到 PowerShell 提示符，`$LASTEXITCODE=130`；未复现失败。
- 仅验证 CLI 的 Windows 信号/退出码路径；未验证真实 OS 句柄关闭/泄漏、强制终止（TerminateProcess）、服务控制管理器、电源事件、进程句柄计数与桌面 `serve` 退出。
- 平台退出码与计划一致：非法参数 2，Ctrl+C 130；未验证 Windows 退出码在重定向/父进程场景下的行为。
- m0 的 Windows x64/NFC/K06、独立实现等其它剩余项仍 NOT_RUN。

## 回退

删除本证据；还原 `openspec/changes/m0-residual-backlog/tasks.md` 1.4b2b1/b2 与 `WORK.md` 本条；无需改源码。
