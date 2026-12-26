import { rmSync } from "node:fs";
import { buildV06Page } from "./v06_lib.mjs";
import { launchChrome, pressKey } from "./v01_lib.mjs";

const checks = [];
function check(name, condition, detail) {
  checks.push({ name, ok: !!condition, detail });
  if (!condition) throw new Error(name + (detail === undefined ? "" : ": " + (typeof detail === "string" ? detail : JSON.stringify(detail))));
}
const sleep = ms => new Promise(r => setTimeout(r, ms));
const { path, dir } = buildV06Page();
let browser;
try {
  browser = await launchChrome(path, 1440, 900);
  const { cdp } = browser;
  await cdp.waitFor("document.querySelectorAll('#inbox .thread').length >= 2 && document.querySelectorAll('#files .file-task').length >= 4", 8000);
  await cdp.waitFor("document.getElementById('thread-name').textContent === '林知夏'", 5000);
  const v06 = await cdp.evaluate("window.__v06");
  const tasks = v06.tasks;

  // 1) Files center: centered layout, recent files, summary card, states, secondary details off first screen.
  await cdp.evaluate("document.getElementById('nav-files').click();");
  await cdp.waitFor("document.getElementById('page-files').hidden === false", 4000);
  await sleep(160);
  const filesPage = await cdp.evaluate(`(() => {
    const page = document.getElementById('page-files');
    const inner = page.querySelector('.files-inner');
    const cs = inner ? getComputedStyle(inner) : null;
    const hero = page.querySelector('.files-hero-card');
    const rows = Array.from(document.querySelectorAll('#files .file-task')).map(r => ({
      id: r.getAttribute('data-transfer-id'), text: r.innerText, cls: r.className,
      state: r.getAttribute('data-state') || '', focused: document.activeElement === r,
    }));
    const secondary = document.getElementById('files-secondary');
    const pathInput = document.getElementById('file-send-path');
    const events = document.getElementById('files-events');
    return {
      inner: inner ? { maxWidth: cs.maxWidth, padding: cs.padding, width: inner.getBoundingClientRect().width } : null,
      headText: (page.querySelector('.files-head') || {}).innerText || '',
      heroText: hero ? hero.innerText : '',
      heroSvg: !!(hero && hero.querySelector('svg')),
      share: (document.getElementById('share-file-button') || {}).textContent || '',
      summary: (document.getElementById('files-summary') || {}).textContent || '',
      rows,
      secondaryOpen: secondary ? secondary.open : null,
      pathHidden: pathInput && secondary ? (!secondary.open && (pathInput.getBoundingClientRect().width === 0 || pathInput.getBoundingClientRect().height === 0)) : null,
      eventsHidden: events && secondary ? !secondary.open : null,
    };
  })()`);
  check("files_centered_860_with_recent_files_and_primary_action", filesPage.inner && filesPage.inner.maxWidth === "860px" && filesPage.inner.padding === "24px" && filesPage.headText.includes("最近文件") && filesPage.headText.includes("个人空间") && filesPage.heroText.includes("文件中心") && filesPage.heroSvg && filesPage.share.includes("共享文件") && filesPage.summary.includes("任务"), filesPage);
  check("files_rows_show_real_tasks_states_and_no_fictional_names", filesPage.rows.length === 4 && filesPage.rows.find(r => r.id === tasks.writing && r.text.includes("接收中")) && filesPage.rows.find(r => r.id === tasks.paused && r.text.includes("已暂停")) && filesPage.rows.find(r => r.id === tasks.failed && r.text.includes("失败")) && filesPage.rows.find(r => r.id === tasks.saved && r.text.includes("已保存")) && filesPage.rows.every(r => r.text.includes("文件名待获取")), filesPage.rows);
  check("files_path_address_and_event_log_moved_off_first_screen", filesPage.secondaryOpen === false && filesPage.pathHidden === true && filesPage.eventsHidden === true, { open: filesPage.secondaryOpen, pathHidden: filesPage.pathHidden });

  // 2) Task detail + pause/resume transitions; failed/saved states honest.
  await cdp.evaluate(`document.querySelector('#files .file-task[data-transfer-id="${tasks.writing}"]').click()`);
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent.includes('文件任务')", 3000);
  const taskDialog = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, pause:!!document.getElementById('file-task-pause'), resume:!!document.getElementById('file-task-resume'), pauseDisabled:document.getElementById('file-task-pause') ? document.getElementById('file-task-pause').disabled : null})");
  check("file_task_dialog_shows_state_and_available_pause", taskDialog.text.includes("接收中") && taskDialog.text.includes("5.0 MB") && taskDialog.pause && taskDialog.pauseDisabled === false && taskDialog.resume === false, taskDialog);
  await cdp.evaluate("document.getElementById('file-task-pause').click();");
  await cdp.waitFor("window.__files.find(f => f.transfer_id === " + JSON.stringify(tasks.writing) + ").state === 'PAUSED'", 4000);
  await cdp.waitFor("document.getElementById('file-task-resume')", 4000);
  const pauseCall = await cdp.evaluate("window.__calls.filter(c => c.method === 'POST' && c.url === '/api/v1/files/pause').map(c => JSON.parse(c.body))");
  check("file_task_pause_uses_real_endpoint_and_updates_state", pauseCall.length >= 1 && pauseCall[pauseCall.length - 1].transfer_id === tasks.writing && typeof pauseCall[pauseCall.length - 1].operation_id === "string" && (await cdp.evaluate("document.getElementById('file-task-resume') !== null")), pauseCall);
  await cdp.evaluate("document.getElementById('file-task-resume').click();");
  await cdp.waitFor("window.__files.find(f => f.transfer_id === " + JSON.stringify(tasks.writing) + ").state === 'WRITING'", 4000);
  const resumeCall = await cdp.evaluate("window.__calls.filter(c => c.method === 'POST' && c.url === '/api/v1/files/resume').map(c => JSON.parse(c.body))");
  check("file_task_resume_uses_real_endpoint", resumeCall.length >= 1 && resumeCall[resumeCall.length - 1].transfer_id === tasks.writing, resumeCall);
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(120);
  await cdp.evaluate(`document.querySelector('#files .file-task[data-transfer-id="${tasks.failed}"]').click()`);
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent.includes('文件任务')", 3000);
  const failedTask = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, pause:!!document.getElementById('file-task-pause'), resume:!!document.getElementById('file-task-resume')})");
  check("failed_file_task_has_no_pause_or_resume_and_shows_failure", failedTask.text.includes("失败") && !failedTask.pause && !failedTask.resume, failedTask);
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(100);
  await cdp.evaluate(`document.querySelector('#files .file-task[data-transfer-id="${tasks.saved}"]').click()`);
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent.includes('文件任务')", 3000);
  const savedTask = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, pause:!!document.getElementById('file-task-pause'), resume:!!document.getElementById('file-task-resume')})");
  check("saved_file_task_shows_saved_evidence_without_invalid_actions", savedTask.text.includes("已保存") && savedTask.text.includes("保存证据") && !savedTask.pause && !savedTask.resume, savedTask);
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(100);

  // 3) Share dialog: selection/confirmation, cancel preserves input, real send, failure preserves input.
  const sendsBefore = await cdp.evaluate("window.__filesSendBodies.length");
  await cdp.evaluate("document.getElementById('share-file-button').click();");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '共享文件'", 3000);
  const shareDialog = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, hasPath:!!document.getElementById('file-share-path'), hasAddr:!!document.getElementById('file-share-addr'), hasData:!!document.getElementById('file-share-data-addr'), hasConfirm:!!document.getElementById('file-share-confirm')})");
  check("share_file_opens_selection_and_confirmation_dialog", shareDialog.text.includes("发送到当前会话") && shareDialog.text.includes("林知夏") && shareDialog.hasPath && shareDialog.hasAddr && shareDialog.hasData && shareDialog.hasConfirm, shareDialog);
  await cdp.evaluate("(() => { const p=document.getElementById('file-share-path'); p.value='/tmp/share.bin'; p.dispatchEvent(new Event('input',{bubbles:true})); const a=document.getElementById('file-share-addr'); a.value='127.0.0.1:49311'; a.dispatchEvent(new Event('input',{bubbles:true})); const d=document.getElementById('file-share-data-addr'); d.value='127.0.0.1:49312'; d.dispatchEvent(new Event('input',{bubbles:true})); })()");
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(100);
  check("share_cancel_issues_no_send", (await cdp.evaluate("window.__filesSendBodies.length")) === sendsBefore);
  await cdp.evaluate("document.getElementById('share-file-button').click();");
  await cdp.waitFor("!!document.getElementById('file-share-path')", 3000);
  const sharePreserved = await cdp.evaluate("({path:document.getElementById('file-share-path').value, addr:document.getElementById('file-share-addr').value, data:document.getElementById('file-share-data-addr').value})");
  check("share_cancel_preserves_input", sharePreserved.path === "/tmp/share.bin" && sharePreserved.addr === "127.0.0.1:49311" && sharePreserved.data === "127.0.0.1:49312", sharePreserved);
  await cdp.evaluate("document.getElementById('file-share-confirm').click();");
  await cdp.waitFor("window.__filesSendBodies.length === " + (sendsBefore + 1), 4000);
  await cdp.waitFor("document.getElementById('file-share-status').textContent.includes('已保存')", 4000);
  const shareSent = await cdp.evaluate("window.__filesSendBodies[window.__filesSendBodies.length-1]");
  check("share_confirm_uses_real_file_send_payload", shareSent.path === "/tmp/share.bin" && shareSent.addr === "127.0.0.1:49311" && shareSent.data_addr === "127.0.0.1:49312" && shareSent.target_endpoint === "a1".repeat(16) && shareSent.conversation_id === v06.cids.C && shareSent.local_domain === "11".repeat(16) && shareSent.local_peer === "12".repeat(16) && typeof shareSent.operation_id === "string", shareSent);
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(200);
  const afterShareRows = await cdp.evaluate("Array.from(document.querySelectorAll('#files .file-task')).map(r => r.getAttribute('data-transfer-id'))");
  check("share_success_refreshes_file_tasks", afterShareRows.includes("d9".repeat(16)), afterShareRows);
  // Failure preserves input.
  await cdp.evaluate("window.__failFilesSend = true;");
  await cdp.evaluate("document.getElementById('share-file-button').click();");
  await cdp.waitFor("!!document.getElementById('file-share-confirm')", 3000);
  await cdp.evaluate("document.getElementById('file-share-confirm').click();");
  await cdp.waitFor("document.getElementById('file-share-status').textContent.includes('失败')", 4000);
  const shareFailed = await cdp.evaluate("({status:document.getElementById('file-share-status').textContent, path:document.getElementById('file-share-path').value, open:!!document.querySelector('dialog[open]')})");
  check("share_failure_reports_error_and_preserves_input", shareFailed.open && shareFailed.status.includes("失败") && shareFailed.path === "/tmp/share.bin", shareFailed);
  await cdp.evaluate("document.getElementById('app-dialog-close').click(); window.__failFilesSend = false;");
  await sleep(100);

  // 4) Empty files: honest empty state + next step.
  await cdp.evaluate("window.__files = []; document.getElementById('refresh').click();");
  await cdp.waitFor("document.querySelectorAll('#files .file-task').length === 0", 4000);
  const filesEmpty = await cdp.evaluate("({text:document.getElementById('files').innerText, buttons:Array.from(document.querySelectorAll('#files button')).map(b => b.textContent), rows:document.querySelectorAll('#files .file-task').length})");
  check("files_empty_state_has_next_step_without_fictional_files", filesEmpty.rows === 0 && filesEmpty.text.includes("暂无文件任务") && filesEmpty.buttons.some(t => t.includes("共享文件")), filesEmpty);
  const restoredTasks = [tasks.writing, tasks.paused, tasks.failed, tasks.saved].map(id => ({ transfer_id: id, direction: "incoming", state: id === tasks.writing ? "WRITING" : id === tasks.paused ? "PAUSED" : id === tasks.failed ? "FAILED" : "SAVED", epoch: 2, file_count: 1, total_bytes: 1024, final_digest_present: id === tasks.saved, saved_evidence: id === tasks.saved, checkpoint_present: true, conversation_id: v06.cids.C }));
  await cdp.evaluate("window.__files = " + JSON.stringify(restoredTasks) + "; document.getElementById('refresh').click();");
  await cdp.waitFor("document.querySelectorAll('#files .file-task').length === 4", 5000);

  // 4b) File actions must follow reported capabilities, not only row state.
  await cdp.evaluate("window.__filesCaps = { pause: false, resume: false }; document.getElementById('refresh').click();");
  await cdp.waitFor("document.querySelectorAll('#files .file-task').length === 4", 5000);
  await cdp.evaluate(`document.querySelector('#files .file-task[data-transfer-id="${tasks.paused}"]').click()`);
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent.includes('文件任务')", 3000);
  const cappedTask = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, pause:!!document.getElementById('file-task-pause'), resume:!!document.getElementById('file-task-resume')})");
  check("file_task_actions_respect_reported_capabilities", cappedTask.text.includes("已暂停") && !cappedTask.pause && !cappedTask.resume, cappedTask);
  await cdp.evaluate("document.getElementById('app-dialog-close').click(); window.__filesCaps = { pause: true, resume: true }; document.getElementById('refresh').click();");
  await sleep(150);

  // 4c) Sender recoverable failed outgoing task exposes real resume send.
  const retryTask = {
    transfer_id: "d5".repeat(16),
    local_domain: "11".repeat(16),
    local_peer: "12".repeat(16),
    origin_domain: "21".repeat(16),
    origin_peer: "22".repeat(16),
    endpoint_id: "a1".repeat(16),
    direction: "outgoing",
    state: "FAILED",
    epoch: 1,
    file_count: 1,
    total_bytes: 1048576,
    final_digest_present: false,
    saved_evidence: false,
    checkpoint_present: false,
    conversation_id: v06.cids.C,
    name: "retry-real.bin",
    retry: { path: "/tmp/retry-real.bin", addr: "127.0.0.1:49311", data_addr: "127.0.0.1:49312", last_epoch: 1 },
  };
  await cdp.evaluate("window.__filesCaps = { pause: true, resume: true, resume_send: true }; window.__files.unshift(" + JSON.stringify(retryTask) + "); document.getElementById('refresh').click();");
  await cdp.waitFor(`document.querySelectorAll('#files .file-task').length === 5 && !!document.querySelector('#files .file-task[data-transfer-id="${retryTask.transfer_id}"]')`, 5000);
  const retryRow = await cdp.evaluate(`(() => { const r=document.querySelector('#files .file-task[data-transfer-id="${retryTask.transfer_id}"]'); return { state:r.getAttribute('data-state'), text:r.innerText }; })()`);
  check("failed_outgoing_row_shows_real_name_and_retry_hint", retryRow.state === "FAILED" && retryRow.text.includes("retry-real.bin") && retryRow.text.includes("发出") && retryRow.text.includes("可继续发送"), retryRow);
  await cdp.evaluate(`document.querySelector('#files .file-task[data-transfer-id="${retryTask.transfer_id}"]').click()`);
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '文件任务' && !!document.getElementById('file-task-send-resume')", 3000);
  const retryDialog = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, button:document.getElementById('file-task-send-resume').textContent})");
  check("failed_outgoing_dialog_shows_continue_sending_action", retryDialog.button.includes("继续发送") && retryDialog.text.includes("可继续发送"), retryDialog);
  await cdp.evaluate("document.getElementById('app-dialog-close').click(); window.__filesCaps = { pause: true, resume: true, resume_send: false }; document.getElementById('refresh').click();");
  await cdp.waitFor(`!!document.querySelector('#files .file-task[data-transfer-id="${retryTask.transfer_id}"]')`, 5000);
  await cdp.evaluate(`document.querySelector('#files .file-task[data-transfer-id="${retryTask.transfer_id}"]').click()`);
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '文件任务'", 3000);
  const cappedRetry = await cdp.evaluate("({hasButton:!!document.getElementById('file-task-send-resume'), text:document.querySelector('dialog[open]').innerText})");
  check("failed_outgoing_resume_respects_reported_capability", !cappedRetry.hasButton && cappedRetry.text.includes("可继续发送"), cappedRetry);
  await cdp.evaluate("document.getElementById('app-dialog-close').click(); window.__filesCaps = { pause: true, resume: true, resume_send: true }; window.__failFilesSendResume = true; document.getElementById('refresh').click();");
  await cdp.waitFor(`!!document.querySelector('#files .file-task[data-transfer-id="${retryTask.transfer_id}"]')`, 5000);
  await cdp.evaluate(`document.querySelector('#files .file-task[data-transfer-id="${retryTask.transfer_id}"]').click()`);
  await cdp.waitFor("!!document.getElementById('file-task-send-resume')", 3000);
  await cdp.evaluate("document.getElementById('file-task-send-resume').click();");
  await cdp.waitFor(`document.querySelector('dialog[open]').innerText.includes('继续发送失败')`, 4000);
  const retryFailed = await cdp.evaluate(`(() => { const row=document.querySelector('#files .file-task[data-transfer-id="${retryTask.transfer_id}"]'); return { rowState:row.getAttribute('data-state'), text:document.querySelector('dialog[open]').innerText, button:!!document.getElementById('file-task-send-resume'), bodies:window.__filesSendResumeBodies.length }; })()`);
  check("failed_outgoing_resume_failure_preserves_recoverable_task", retryFailed.rowState === "FAILED" && retryFailed.text.includes("继续发送失败") && retryFailed.text.includes("FILE_SEND_FAILED") && retryFailed.button && retryFailed.bodies === 1, retryFailed);
  await cdp.evaluate("window.__failFilesSendResume = false; document.getElementById('file-task-send-resume').click();");
  await cdp.waitFor(`window.__filesSendResumeBodies.length === 2 && !!document.querySelector('#files .file-task[data-transfer-id="${retryTask.transfer_id}"][data-state="SAVED"]') && document.querySelector('dialog[open]').innerText.includes('已保存')`, 5000);
  const retrySent = await cdp.evaluate("window.__filesSendResumeBodies[window.__filesSendResumeBodies.length - 1]");
  check("failed_outgoing_resume_uses_real_resume_send_payload", retrySent.transfer_id === retryTask.transfer_id && retrySent.last_epoch === 1 && retrySent.path === "/tmp/retry-real.bin" && retrySent.addr === "127.0.0.1:49311" && retrySent.data_addr === "127.0.0.1:49312" && retrySent.target_endpoint === "a1".repeat(16) && retrySent.target_domain === "21".repeat(16) && retrySent.target_peer === "22".repeat(16) && retrySent.conversation_id === v06.cids.C && retrySent.local_domain === "11".repeat(16) && retrySent.local_peer === "12".repeat(16) && typeof retrySent.operation_id === "string", retrySent);
  const retrySaved = await cdp.evaluate(`({dialog:document.querySelector('dialog[open]').innerText, hasButton:!!document.getElementById('file-task-send-resume'), row:document.querySelector('#files .file-task[data-transfer-id="${retryTask.transfer_id}"]').innerText})`);
  check("failed_outgoing_resume_success_updates_saved_evidence_without_retry", retrySaved.dialog.includes("保存证据 有") && !retrySaved.hasButton && retrySaved.row.includes("已保存") && retrySaved.row.includes("保存证据 有"), retrySaved);
  await cdp.evaluate(`document.getElementById('app-dialog-close').click(); window.__files = window.__files.filter(item => item.transfer_id !== "${retryTask.transfer_id}"); document.getElementById('refresh').click();`);
  await cdp.waitFor("document.querySelectorAll('#files .file-task').length === 4", 5000);

  // 5) Notifications first screen: pending events, dedupe/categories, legacy edit form hidden.
  await cdp.evaluate("document.getElementById('nav-notifications').click();");
  await cdp.waitFor("document.getElementById('page-notifications').hidden === false && !!document.querySelector('#notification-events .notification-event-row')", 5000);
  await sleep(180);
  const notifications = await cdp.evaluate(`(() => {
    const page = document.getElementById('page-notifications');
    const inner = page.querySelector('.notifications-inner');
    const cs = inner ? getComputedStyle(inner) : null;
    const rows = Array.from(document.querySelectorAll('#notification-events .notification-event-row')).map(r => ({
      key: r.getAttribute('data-key') || '', category: r.getAttribute('data-category') || '', text: r.innerText,
      shortcut: r.classList.contains('notification-shortcut'),
    }));
    const legacy = document.getElementById('notification-legacy');
    const publish = document.getElementById('publish-notice');
    const noticeBody = document.getElementById('notice-body');
    return {
      inner: inner ? { maxWidth: cs.maxWidth, padding: cs.padding } : null,
      head: (page.querySelector('.notifications-head') || {}).innerText || '',
      rows,
      legacyHidden: legacy ? legacy.hidden : null,
      publishHidden: publish ? publish.offsetParent === null : null,
      bodyHidden: noticeBody ? noticeBody.offsetParent === null : null,
      fakeMention: rows.some(r => r.text.includes("提到了你") || r.text.includes("摄影手册") || r.text.includes("冬季外拍安排")),
    };
  })()`);
  check("notifications_centered_list_and_legacy_edit_form_hidden", notifications.inner && notifications.inner.maxWidth === "860px" && notifications.inner.padding === "24px" && notifications.head.includes("待处理事项") && notifications.head.includes("个人空间") && notifications.legacyHidden === true && notifications.publishHidden === true && notifications.bodyHidden === true, notifications);
  const noticeEvents = notifications.rows.filter(r => r.category === "公告");
  const messageEvents = notifications.rows.filter(r => r.category === "消息");
  const fileEvents = notifications.rows.filter(r => r.category === "文件");
  const relayEvents = notifications.rows.filter(r => r.category === "接力");
  check("notifications_show_real_events_deduped_by_category", noticeEvents.length === 1 && noticeEvents[0].text.includes("第 2 版") && noticeEvents[0].text.includes("待我确认") && messageEvents.length === 1 && messageEvents[0].text.includes("林知夏") && fileEvents.length === 4 && fileEvents.some(r => r.text.includes("失败")) && relayEvents.length === 1 && relayEvents[0].text.includes("git status --short") && notifications.fakeMention === false, notifications.rows);
  const shortcutRows = notifications.rows.filter(r => r.shortcut);
  check("notifications_have_real_shortcuts_not_fake_events", shortcutRows.length === 2 && shortcutRows.some(r => r.text.includes("通知与声音")) && shortcutRows.some(r => r.text.includes("设备验证")), shortcutRows);

  // 6) Event clicks return to correct notice version / conversation / file / relay.
  await cdp.evaluate(`Array.from(document.querySelectorAll('#notification-events .notification-event-row')).find(r => r.getAttribute('data-category') === '公告').click()`);
  await cdp.waitFor("document.getElementById('page-messages').hidden === false && document.getElementById('thread-name').textContent === '山野计划 · 创作组'", 5000);
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群公告'", 5000);
  const noticeClick = await cdp.evaluate("({thread:document.getElementById('thread-name').textContent, dialog:document.querySelector('dialog[open]').innerText})");
  check("notification_notice_event_returns_to_conversation_and_version", noticeClick.thread === "山野计划 · 创作组" && noticeClick.dialog.includes("第 2 版") && noticeClick.dialog.includes("本周六 07:30"), noticeClick);
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(100);
  await cdp.evaluate("document.getElementById('nav-notifications').click();");
  await cdp.waitFor("document.getElementById('page-notifications').hidden === false", 3000);
  await cdp.evaluate(`Array.from(document.querySelectorAll('#notification-events .notification-event-row')).find(r => r.getAttribute('data-category') === '消息').click()`);
  await cdp.waitFor("document.getElementById('page-messages').hidden === false && document.getElementById('thread-name').textContent === '林知夏'", 5000);
  check("notification_unread_event_returns_to_correct_conversation", (await cdp.evaluate("document.getElementById('thread-name').textContent")) === "林知夏");
  await cdp.evaluate("document.getElementById('nav-notifications').click();");
  await cdp.waitFor("document.getElementById('page-notifications').hidden === false", 3000);
  await cdp.evaluate(`Array.from(document.querySelectorAll('#notification-events .notification-event-row')).find(r => r.getAttribute('data-category') === '文件' && r.innerText.includes('失败')).click()`);
  await cdp.waitFor("document.getElementById('page-files').hidden === false", 4000);
  await cdp.waitFor(`!!document.querySelector('#files .file-task[data-transfer-id="${tasks.failed}"].selected')`, 3000);
  const fileClick = await cdp.evaluate(`(() => { const row=document.querySelector('#files .file-task[data-transfer-id="${tasks.failed}"]'); return {page:document.getElementById('page-files').hidden===false, selected:!!(row && row.classList.contains('selected')), focused:!!(row && document.activeElement === row)}; })()`);
  check("notification_file_event_returns_to_correct_file_task", fileClick.page && fileClick.selected && fileClick.focused, fileClick);
  await cdp.evaluate("document.getElementById('nav-notifications').click();");
  await cdp.waitFor("document.getElementById('page-notifications').hidden === false", 3000);
  await cdp.evaluate(`Array.from(document.querySelectorAll('#notification-events .notification-event-row')).find(r => r.getAttribute('data-category') === '接力').click()`);
  await cdp.waitFor("document.getElementById('page-devices').hidden === false && document.getElementById('device-tab-records').hidden === false", 4000);
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent.includes('接力')", 4000);
  const relayClick = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, source:document.getElementById('app').getAttribute('data-devices-source')})");
  check("notification_relay_event_returns_to_correct_relay_record", relayClick.text.includes("git status --short") && relayClick.source === "notifications", relayClick);
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(100);

  // 7) Announcement edit entry belongs to group management and publishes a real correction.
  await cdp.evaluate("document.getElementById('nav-messages').click(); document.getElementById('inbox').querySelector('[data-conversation-id=\"' + window.__v06.cids.G + '\"]') ? null : null;");
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${v06.cids.G}"]').click()`);
  await cdp.waitFor("!!document.querySelector('#info-manage')", 5000);
  await cdp.evaluate("document.getElementById('info-manage').click();");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群管理'", 3000);
  await cdp.evaluate("document.getElementById('manage-publish').click();");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '发布或更正公告'", 3000);
  const editor = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, id:document.getElementById('group-notice-id').value, body:document.getElementById('group-notice-body').value, publish:!!document.getElementById('group-notice-publish')})");
  check("group_management_owns_announcement_editor_with_prefill", editor.id === "group-main" && editor.body.includes("本周六 07:30") && editor.publish && editor.text.includes("重新确认"), editor);
  await cdp.evaluate("(() => { const b=document.getElementById('group-notice-body'); b.value='更正后的群公告：集合时间改为 08:00。'; b.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('group-notice-publish').click(); })()");
  await cdp.waitFor("document.getElementById('group-notice-status').textContent.includes('已发布')", 4000);
  const noticeWrite = await cdp.evaluate("window.__noticeWrites[window.__noticeWrites.length-1]");
  check("group_management_correction_uses_real_notice_publish", noticeWrite && noticeWrite.notice_id === "group-main" && noticeWrite.base_version === 2 && noticeWrite.conversation_id === v06.cids.G && noticeWrite.body.includes("08:00") && typeof noticeWrite.operation_id === "string", noticeWrite);
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(120);

  // 8) Notification shortcuts + empty state.
  await cdp.evaluate("document.getElementById('nav-notifications').click();");
  await cdp.waitFor("document.getElementById('page-notifications').hidden === false", 3000);
  await sleep(120);
  await cdp.evaluate(`Array.from(document.querySelectorAll('#notification-events .notification-event-row')).find(r => r.getAttribute('data-shortcut') === 'preferences').click()`);
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '通知与声音'", 3000);
  check("notification_settings_shortcut_opens_preferences_dialog", (await cdp.evaluate("document.getElementById('app-dialog-title').textContent")) === "通知与声音");
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(100);
  await cdp.evaluate(`Array.from(document.querySelectorAll('#notification-events .notification-event-row')).find(r => r.getAttribute('data-shortcut') === 'device-verify').click()`);
  await cdp.waitFor("document.getElementById('page-devices').hidden === false && document.getElementById('device-connect').hidden === false", 4000);
  check("notification_device_shortcut_opens_pairing_verification", (await cdp.evaluate("document.getElementById('device-connect').hidden")) === false);
  // Empty notifications state.
  await cdp.evaluate("window.__files=[]; window.__notices=[]; window.__relayRecords=[]; window.__conversations = window.__conversations.map(c => Object.assign({}, c, {unread_count:0})); document.getElementById('refresh').click();");
  await cdp.waitFor("document.getElementById('nav-notifications').click() || true", 100);
  await cdp.evaluate("document.getElementById('nav-notifications').click();");
  await cdp.waitFor("document.getElementById('page-notifications').hidden === false && document.getElementById('notification-events').innerText.includes('暂无待处理事项')", 5000);
  const notificationEmpty = await cdp.evaluate("({dynamic:Array.from(document.querySelectorAll('#notification-events .notification-event-row')).filter(r => !r.classList.contains('notification-shortcut')).length, text:document.getElementById('notification-events').innerText})");
  check("notifications_empty_state_is_honest_and_has_no_fake_rows", notificationEmpty.dynamic === 0 && notificationEmpty.text.includes("暂无待处理事项"), notificationEmpty);

  // 9) Settings dialog over original page, layered navigation, cancel restores, save failure/success.
  await cdp.evaluate("document.getElementById('nav-messages').click();");
  await cdp.waitFor("document.getElementById('page-messages').hidden === false", 3000);
  const pageBefore = await cdp.evaluate("({view:document.getElementById('app').getAttribute('data-view'), title:document.getElementById('page-title').textContent})");
  await cdp.evaluate("document.getElementById('nav-settings').click();");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '偏好设置'", 3000);
  const settingsRoot = await cdp.evaluate("({title:document.getElementById('app-dialog-title').textContent, entries:Array.from(document.querySelectorAll('dialog[open] .entry')).map(e => e.innerText), view:document.getElementById('app').getAttribute('data-view'), pageTitle:document.getElementById('page-title').textContent, settingsPageHidden:document.getElementById('page-settings').hidden, settingsPageVisible:document.getElementById('page-settings').hidden === false && !document.getElementById('page-settings').closest('[hidden]')})");
  check("settings_opens_layered_dialog_over_original_page", settingsRoot.view === pageBefore.view && settingsRoot.pageTitle === pageBefore.title && settingsRoot.settingsPageVisible === false && settingsRoot.entries.some(t => t.includes("通知与声音")) && settingsRoot.entries.some(t => t.includes("设备与接力")), settingsRoot);
  await pressKey(cdp, "Escape", "Escape", 27);
  await sleep(150);
  const settingsClosed = await cdp.evaluate("({open:!!document.querySelector('dialog[open]'), active:document.activeElement && document.activeElement.id, view:document.getElementById('app').getAttribute('data-view'), pageTitle:document.getElementById('page-title').textContent})");
  check("settings_escape_returns_to_original_page_and_focus", !settingsClosed.open && settingsClosed.active === "nav-settings" && settingsClosed.view === pageBefore.view && settingsClosed.pageTitle === pageBefore.title, settingsClosed);
  await cdp.evaluate("document.getElementById('nav-settings').click();");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '偏好设置'", 3000);
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(e => e.innerText.includes('通知与声音')).click();");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '通知与声音' && !!document.getElementById('settings-pref-notifications')", 3000);
  const prefsInitial = await cdp.evaluate("({checked:document.getElementById('settings-pref-notifications').checked, volume:document.getElementById('settings-pref-volume').value, entries:Array.from(document.querySelectorAll('dialog[open] label')).map(l => l.innerText)})");
  check("notifications_sound_layer_reflects_real_preferences", prefsInitial.checked === true && prefsInitial.volume === "32" && prefsInitial.entries.some(t => t.includes("新消息通知")) && prefsInitial.entries.some(t => t.includes("试听音量")), prefsInitial);
  await cdp.evaluate("(() => { const c=document.getElementById('settings-pref-notifications'); c.click(); const v=document.getElementById('settings-pref-volume'); v.value='40'; v.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('settings-prefs-cancel').click(); })()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '偏好设置'", 3000);
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(e => e.innerText.includes('通知与声音')).click();");
  await cdp.waitFor("!!document.getElementById('settings-pref-notifications')", 3000);
  const afterCancel = await cdp.evaluate("({checked:document.getElementById('settings-pref-notifications').checked, volume:document.getElementById('settings-pref-volume').value, puts:window.__prefsPutBodies.length})");
  check("settings_cancel_restores_old_values_without_saving", afterCancel.checked === true && afterCancel.volume === "32" && afterCancel.puts === 0, afterCancel);
  // Save failure does not show saved and preserves draft.
  await cdp.evaluate("(() => { document.getElementById('settings-pref-notifications').click(); const v=document.getElementById('settings-pref-volume'); v.value='40'; v.dispatchEvent(new Event('input',{bubbles:true})); window.__failPrefsPut = true; document.getElementById('settings-prefs-save').click(); })()");
  await cdp.waitFor("document.getElementById('settings-prefs-status').textContent.includes('保存失败')", 4000);
  const saveFailed = await cdp.evaluate("({status:document.getElementById('settings-prefs-status').textContent, checked:document.getElementById('settings-pref-notifications').checked, volume:document.getElementById('settings-pref-volume').value, saved:document.getElementById('settings-prefs-status').textContent.includes('已保存')})");
  check("settings_save_failure_does_not_claim_saved_and_keeps_draft", saveFailed.status.includes("保存失败") && saveFailed.saved === false && saveFailed.checked === false && saveFailed.volume === "40", saveFailed);
  await cdp.evaluate("document.getElementById('app-dialog-close').click(); window.__failPrefsPut = false;");
  await sleep(100);
  await cdp.evaluate("document.getElementById('nav-settings').click();");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '偏好设置'", 3000);
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(e => e.innerText.includes('通知与声音')).click();");
  await cdp.waitFor("!!document.getElementById('settings-pref-notifications')", 3000);
  const afterFailClose = await cdp.evaluate("({checked:document.getElementById('settings-pref-notifications').checked, volume:document.getElementById('settings-pref-volume').value})");
  check("settings_close_after_failure_discards_draft", afterFailClose.checked === true && afterFailClose.volume === "32", afterFailClose);
  // Save success.
  await cdp.evaluate("(() => { document.getElementById('settings-pref-notifications').click(); const v=document.getElementById('settings-pref-volume'); v.value='40'; v.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('settings-prefs-save').click(); })()");
  await cdp.waitFor("document.getElementById('settings-prefs-status').textContent.includes('已保存修订 1')", 4000);
  const savedPrefs = await cdp.evaluate("({status:document.getElementById('settings-prefs-status').textContent, bodies:window.__prefsPutBodies.slice(), prefs:window.__prefs, revision:window.__prefsRevision})");
  const prefBody = savedPrefs.bodies[savedPrefs.bodies.length - 1];
  check("settings_save_uses_real_preferences_put_payload", savedPrefs.status.includes("已保存修订 1") && prefBody.base_revision === 0 && prefBody.preferences.alerts.notifications_enabled === false && prefBody.preferences.audio.volume === 40 && savedPrefs.revision === 1, savedPrefs);
  await cdp.evaluate("document.getElementById('settings-back').click();");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '偏好设置'", 3000);
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(e => e.innerText.includes('设备与接力')).click();");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '设备与接力'", 3000);
  const deviceLayer = await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).map(e => e.innerText)");
  check("settings_devices_relay_layer_has_real_entries", deviceLayer.some(t => t.includes("打开我的设备")) && deviceLayer.some(t => t.includes("手动连接与配对")), deviceLayer);
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(e => e.innerText.includes('打开我的设备')).click();");
  await cdp.waitFor("document.getElementById('page-devices').hidden === false && document.getElementById('device-tab-sync').hidden === false", 4000);
  const deviceFromSettings = await cdp.evaluate("({dialogOpen:!!document.querySelector('dialog[open]'), view:document.getElementById('app').getAttribute('data-view'), source:document.getElementById('app').getAttribute('data-devices-source'), sync:document.getElementById('device-tab-sync').hidden === false, selected:document.getElementById('tab-sync').getAttribute('aria-selected')})");
  check("settings_device_layer_navigates_to_devices_sync_workspace", !deviceFromSettings.dialogOpen && deviceFromSettings.view === "devices" && deviceFromSettings.source === "settings" && deviceFromSettings.sync && deviceFromSettings.selected === "true", deviceFromSettings);

  // 10) Profile keeps personal info + real capability entries only.
  await cdp.evaluate("document.getElementById('nav-profile').click();");
  await cdp.waitFor("document.getElementById('page-profile').hidden === false && !!document.querySelector('.profile-inner')", 4000);
  const profile = await cdp.evaluate(`(() => {
    const page = document.getElementById('page-profile');
    const inner = page.querySelector('.profile-inner');
    const entries = Array.from(page.querySelectorAll('.profile-entry')).map(e => ({ text: e.innerText, id: e.id }));
    const member = document.getElementById('member-save');
    const projections = document.getElementById('projections');
    const legacy = document.getElementById('profile-legacy');
    return {
      inner: !!inner,
      text: inner ? inner.innerText : '',
      entries,
      memberVisible: member ? member.offsetParent !== null : false,
      projectionsVisible: projections ? projections.offsetParent !== null : false,
      legacyHidden: legacy ? legacy.hidden : false,
    };
  })()`);
  check("profile_shows_personal_info_and_real_capability_entries_only", profile.inner && profile.text.includes("个人空间") && profile.entries.some(e => e.text.includes("我的设备")) && profile.entries.some(e => e.text.includes("通知中心")) && profile.entries.some(e => e.text.includes("偏好设置")) && !profile.memberVisible && !profile.projectionsVisible && profile.legacyHidden === true, profile);
  await cdp.evaluate("document.getElementById('profile-devices').click();");
  await cdp.waitFor("document.getElementById('page-devices').hidden === false", 4000);
  check("profile_devices_entry_opens_workspace_with_source", (await cdp.evaluate("document.getElementById('app').getAttribute('data-devices-source')")) === "profile");
  await cdp.evaluate("document.getElementById('nav-profile').click();");
  await cdp.waitFor("document.getElementById('page-profile').hidden === false", 3000);
  await cdp.evaluate("document.getElementById('profile-notifications').click();");
  await cdp.waitFor("document.getElementById('page-notifications').hidden === false", 3000);
  check("profile_notifications_entry_opens_notifications_center", (await cdp.evaluate("document.getElementById('app').getAttribute('data-view')")) === "notifications");
  await cdp.evaluate("document.getElementById('nav-profile').click();");
  await cdp.waitFor("document.getElementById('page-profile').hidden === false", 3000);
  await cdp.evaluate("document.getElementById('profile-settings').click();");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '偏好设置'", 3000);
  check("profile_settings_entry_opens_preferences_dialog", (await cdp.evaluate("document.getElementById('app-dialog-title').textContent")) === "偏好设置");
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(100);

  console.log("V06_FILES_NOTIFICATIONS_SETTINGS_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })) }));
} catch (error) {
  console.log("V06_FILES_NOTIFICATIONS_SETTINGS_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
  try { rmSync(dir, { recursive: true, force: true }); } catch {}
}
