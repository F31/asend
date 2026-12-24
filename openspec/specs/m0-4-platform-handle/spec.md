# m0-4-platform-handle Specification

## Purpose
TBD - created by archiving change m0-4-platform-handle. Update Purpose after archive.
## Requirements
### Requirement: OS 句柄生命周期绑定与退出原因
系统 MUST 支持将真实 OS 句柄绑定到停机控制器计数，绑定期间计数+1，句柄关闭/Drop 时计数-1；停止中 MUST 拒绝新绑定；信号停机 MUST 返回原因并可映射常规退出码（Normal 0、Interrupt/CtrlC 130、Terminate 143）。

#### Scenario: 句柄绑定与释放
- **WHEN** 在 Unix 上将 /dev/null 的 OwnedFd 绑定到 LoadControl，然后释放
- **THEN** handles 从 0→1→0；Stopping 后再次绑定返回 Busy 且计数不变

#### Scenario: SIGTERM 原因
- **WHEN** 安装 watcher 并收到 SIGTERM
- **THEN** wait_with_exit 返回 Terminate、退出码 143，LoadControl 进入 Stopping

