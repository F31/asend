# m0-4-resume-replay Specification

## Purpose
TBD - created by archiving change m0-4-resume-replay. Update Purpose after archive.
## Requirements
### Requirement: RESUME 并发防护与同 ID 重放
正在处理 RESUME（状态 Recover）时，不同 RESUME MUST 返回 BUSY；同一 resume_id 同参数在 Armed、票据未消费且未过期时 MUST 重放原区间与 ACCEPT，MUST 不递增代次、不更换票据；票据已消费/过期或换 resume_id MUST 拒绝并返回 STATE。

#### Scenario: 并发不同请求 BUSY
- **WHEN** 首次 RESUME 已进入 Recover 且尚未 ACCEPT，再次提交不同 resume_id 或重复请求
- **THEN** 返回 BUSY，原恢复状态与 epoch 不被覆盖

#### Scenario: 同 ID 重放并完成传输
- **WHEN** 首次 RESUME 已 ACCEPT，发送方在等待 D 时重发相同 resume_id 与 last_epoch，随后用原票据打开 D
- **THEN** 接收方重发相同区间/新代次/原票据 ACCEPT；传输继续并提交为 SAVED

