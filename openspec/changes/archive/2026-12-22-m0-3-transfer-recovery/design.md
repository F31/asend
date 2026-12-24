## Context
M0.3c 端到端正常流已通；P07.1/P08/P09 要求在 DATA 断开时 PAUSED、通过 RESUME 新代次续传、终态不可回退。

## Goals / Non-Goals
**Goals:** DATA 断开 PAUSED 与检查点；STATUS PAUSED/SAVED；RESUME 过时 epoch 拒绝；合法 RESUME 区间列表/新代次票据/增量块续传；SAVED 后 Cancel/Resume 不回退；REJECT/CANCEL 终态守卫。
**Non-Goals:** 等待 D 首连时并发 CANCEL/REJECT select、Reject/错误 STATE 帧统一发送、60s/30s 超时器、同 resume_id 重放、并发 RESUME BUSY、票据三失败关闭 D、D 背压、双机/断电/Windows/NFC。

## Decisions
1. DataChannel 接收错误统一 pause_on_disconnect 并进入控制等待循环，避免丢失连接检查点。
2. 接收端 RESUME 依次发送区间行（last=0）与零标记（last=1），mgr.accept_resume 生成新代次票据后发送 Accept。
3. 终态 Saved 后控制循环对 Status/Cancel/Resume 均回原 Saved；CANCELLED 拒绝后续提交。
