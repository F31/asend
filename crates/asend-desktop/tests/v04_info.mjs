import { mkdirSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { buildV04Page } from "./v04_lib.mjs";
import { launchChrome, pressKey } from "./v01_lib.mjs";

const checks = [];
function check(name, condition, detail) {
  checks.push({ name, ok: !!condition, detail });
  if (!condition) throw new Error(name + (detail === undefined ? "" : ": " + (typeof detail === "string" ? detail : JSON.stringify(detail))));
}
const sleep = ms => new Promise(r => setTimeout(r, ms));

const { path, dir } = buildV04Page();
let browser;
try {
  browser = await launchChrome(path, 1440, 900);
  const { cdp } = browser;
  await cdp.waitFor("document.querySelectorAll('#inbox .thread').length >= 8", 8000);
  const v04 = await cdp.evaluate("window.__v04");
  const cids = v04.cids;
  const transfers = v04.transfers;
  const selectConv = async (cid) => {
    await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${cid}"]').click()`);
  };
  await cdp.waitFor("!!document.querySelector('#info-members .member-chip')", 6000);
  await sleep(120);

  // 1) Group info modules
  const groupInfo = await cdp.evaluate(`(() => {
    const info = document.getElementById('thread-info');
    const strip = document.getElementById('notice-strip');
    const chips = Array.from(info.querySelectorAll('#info-members .member-chip')).map(c => ({
      text: c.innerText,
      avatar: !!c.querySelector('.object-avatar'),
      revoked: c.classList.contains('revoked') || c.getAttribute('data-revoked') === 'true',
      name: (c.querySelector('.member-chip-name') || {}).textContent || '',
    }));
    const rows = Array.from(info.querySelectorAll('#info-files .info-file-row')).map(r => ({
      transferId: r.getAttribute('data-transfer-id'),
      text: r.innerText,
    }));
    const pin = info.querySelector('#info-pin');
    const manageEl = info.querySelector('#info-manage');
    return {
      title: (info.querySelector('#info-title') || {}).textContent || '',
      text: info.innerText,
      chips,
      membersAll: (info.querySelector('#info-members-all') || {}).textContent || '',
      announcement: (info.querySelector('#info-announcement') || {}).innerText || '',
      manage: { innerText: manageEl ? manageEl.innerText : '', disabled: manageEl ? manageEl.disabled : true },
      filesAll: (info.querySelector('#info-files-all') || {}).textContent || '',
      rows,
      prefs: (info.querySelector('#info-prefs') || {}).innerText || '',
      pinDisabled: !!(pin && pin.disabled),
      stripHidden: strip ? strip.hidden : null,
      stripText: strip ? strip.innerText : "",
      stripFollowsHead: !!(strip && strip.previousElementSibling && strip.previousElementSibling.classList.contains('thread-head')),
      dialogOpen: !!document.querySelector('dialog[open]'),
    };
  })()`);
  check("group_info_has_prototype_modules", groupInfo.title === "群聊信息" && groupInfo.text.includes("群成员") && groupInfo.chips.length === 4 && groupInfo.membersAll.includes("查看全部") && groupInfo.announcement.includes("群公告") && groupInfo.announcement.includes("第 2 版") && groupInfo.announcement.includes("待我确认") && groupInfo.manage.innerText.includes("群管理") && !groupInfo.manage.disabled && groupInfo.filesAll.includes("全部") && groupInfo.prefs.includes("个人偏好") && groupInfo.prefs.includes("会话提醒") && groupInfo.prefs.includes("跟随全局") && groupInfo.prefs.includes("置顶会话") && groupInfo.pinDisabled, groupInfo);
  check("group_member_grid_has_avatars_and_revoked_mark", groupInfo.chips.every(c => c.avatar) && groupInfo.chips.some(c => c.name === "顾言") && groupInfo.chips.some(c => c.name === "周予安" && c.revoked), groupInfo.chips);
  check("group_shared_files_are_rows", groupInfo.rows.length === 2 && groupInfo.rows[0].transferId === transfers.t1 && groupInfo.rows[0].text.includes("文件名待获取") && groupInfo.rows[0].text.includes("已就绪") && groupInfo.rows[1].transferId === transfers.t2 && groupInfo.rows[1].text.includes("已保存"), groupInfo.rows);
  check("group_pending_announcement_strip_under_header", groupInfo.stripHidden === false && groupInfo.stripFollowsHead && groupInfo.stripText.includes("群公告") && groupInfo.stripText.includes("本周六 07:30") && groupInfo.stripText.includes("待确认") && groupInfo.dialogOpen === false, groupInfo.stripText);

  // 2) Members view-all + permission dialog + revoked negative + group management entry
  await cdp.evaluate("document.getElementById('info-members-all').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent.includes('群成员')", 3000);
  const memberRows = await cdp.evaluate(`Array.from(document.querySelectorAll('dialog[open] .member-row')).map(r => ({
    text: r.innerText,
    disabled: r.disabled,
    revoked: r.getAttribute('data-revoked') === 'true',
    domain: r.getAttribute('data-domain-id'),
    peer: r.getAttribute('data-peer-id'),
    effective: r.getAttribute('data-effective') || '',
  }))`);
  const revokedRow = memberRows.find(r => r.revoked);
  const deniedRow = memberRows.find(r => r.effective === 'deny' && !r.revoked);
  const allowRow = memberRows.find(r => r.effective === 'allow' && !r.revoked);
  const inheritRow = memberRows.find(r => r.effective === 'inherit' && !r.revoked);
  const expiredRow = memberRows.find(r => r.text.includes("过期"));
  check("members_dialog_lists_all_with_server_permissions", memberRows.length === 6 && revokedRow && revokedRow.disabled && revokedRow.text.includes("已撤销") && deniedRow && deniedRow.text.includes("拒绝") && allowRow && allowRow.text.includes("允许") && inheritRow && inheritRow.text.includes("继承") && expiredRow && expiredRow.text.includes("继承"), memberRows);
  const callsBeforeRevoked = await cdp.evaluate("window.__calls.filter(c => c.method === 'PUT' && c.url === '/api/v1/members').length");
  await cdp.evaluate(`(() => { const row = Array.from(document.querySelectorAll('dialog[open] .member-row')).find(r => r.getAttribute('data-revoked') === 'true'); row.click(); })()`);
  await sleep(120);
  const afterRevoked = await cdp.evaluate("({title:document.getElementById('app-dialog-title').textContent, puts:window.__calls.filter(c => c.method === 'PUT' && c.url === '/api/v1/members').length})");
  check("revoked_member_cannot_open_permission_or_submit", afterRevoked.title.includes("群成员") && afterRevoked.puts === callsBeforeRevoked, afterRevoked);
  // Open permission dialog for an allowed member and save a deny rule.
  await cdp.evaluate(`(() => { const row = Array.from(document.querySelectorAll('dialog[open] .member-row')).find(r => r.getAttribute('data-effective') === 'allow'); row.click(); })()`);
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '成员权限' && !!document.getElementById('member-dialog-save')", 4000);
  await cdp.waitFor("document.getElementById('member-dialog-status').textContent.indexOf('当前版本') >= 0 || !document.getElementById('member-dialog-save').disabled", 3000);
  const permReady = await cdp.evaluate("({disabled:document.getElementById('member-dialog-save').disabled, status:document.getElementById('member-dialog-status').textContent, base:document.getElementById('member-dialog-base-version') ? document.getElementById('member-dialog-base-version').value : '', text:document.querySelector('dialog[open]').innerText})");
  check("permission_dialog_shows_server_state_and_version", permReady.disabled === false && permReady.status.includes("版本") && permReady.text.includes("服务端生效"), permReady);
  await cdp.evaluate("(() => { const p=document.getElementById('member-dialog-permission'); p.value='deny'; p.dispatchEvent(new Event('change',{bubbles:true})); const s=document.getElementById('member-dialog-scope'); s.value='all'; s.dispatchEvent(new Event('change',{bubbles:true})); document.getElementById('member-dialog-save').click(); })()");
  await cdp.waitFor("document.getElementById('member-dialog-status').textContent.includes('已保存权限')", 4000);
  const permSave = await cdp.evaluate("window.__calls.filter(c => c.method === 'PUT' && c.url === '/api/v1/members').map(c => JSON.parse(c.body))");
  const lastPerm = permSave[permSave.length - 1];
  check("member_permission_save_uses_server_version_payload", permSave.length === 1 && lastPerm.conversation_id === cids.G && lastPerm.base_version === 2 && lastPerm.permission === "deny" && lastPerm.scope === "all" && lastPerm.expires_at_ms === null && typeof lastPerm.operation_id === "string" && lastPerm.member_domain.length === 32 && lastPerm.member_peer.length === 32, lastPerm);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(120);
  // Reopen members to see server-updated row.
  await cdp.evaluate("document.getElementById('info-members-all').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent.includes('群成员')", 3000);
  const updatedMembers = await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .member-row')).map(r => ({effective:r.getAttribute('data-effective')||'', text:r.innerText}))");
  const changedRow = updatedMembers.find(r => r.text.includes("顾言"));
  check("member_permission_result_refreshes_from_server", changedRow && changedRow.effective === "deny" && changedRow.text.includes("拒绝"), changedRow);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);
  await cdp.evaluate("document.getElementById('info-manage').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群管理'", 3000);
  const manage = await cdp.evaluate(`Array.from(document.querySelectorAll('dialog[open] .entry')).map(e => ({id:e.id, text:e.innerText, disabled:e.disabled, status:(e.querySelector('.entry-status')||{}).textContent||''}))`);
  const manageHosting = manage.find(e => e.id === "manage-hosting");
  check("group_manage_dialog_has_real_entries_and_enabled_hosting_wizard", manage.some(e => e.id === "manage-members" && !e.disabled && e.text.includes("成员与权限")) && manage.some(e => e.id === "manage-notices" && !e.disabled) && manage.some(e => e.id === "manage-publish" && !e.disabled) && manageHosting && !manageHosting.disabled && manageHosting.text.includes("群组托管") && manageHosting.text.includes("预览"), manage);
  await cdp.evaluate("document.getElementById('manage-hosting').click()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '群组托管' && !!document.getElementById('hosting-wizard')", 3000);
  await cdp.waitFor("!!document.getElementById('hosting-status') && document.getElementById('hosting-status').textContent.includes('已读取真实托管状态')", 3000);
  const hostingWizard = await cdp.evaluate("({title:document.getElementById('app-dialog-title').textContent, hasForm:!!document.getElementById('hosting-endpoint') && !!document.getElementById('hosting-action-storage') && !!document.getElementById('hosting-preview-button'), status:document.getElementById('hosting-status').textContent, existing:document.getElementById('hosting-existing').innerText})");
  check("group_hosting_wizard_opens_real_options_and_reads_projection", hostingWizard.title === "群组托管" && hostingWizard.hasForm && hostingWizard.status.includes("真实托管状态") && hostingWizard.existing.includes("当前状态"), hostingWizard);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);
  await cdp.evaluate("document.getElementById('info-manage').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群管理'", 3000);
  await cdp.evaluate("document.getElementById('manage-members').click()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent.includes('群成员')", 3000);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);

  // 2b) Local group title editing in group management with failure/cancel/save.
  await cdp.evaluate("document.getElementById('info-manage').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群管理'", 3000);
  check("group_manage_has_local_title_entry", await cdp.waitFor("!!document.getElementById('manage-title')", 3000));
  const titleEntry = await cdp.evaluate("({text:document.getElementById('manage-title').innerText, disabled:document.getElementById('manage-title').disabled})");
  check("group_title_entry_explains_local_untrusted_name", titleEntry.disabled === false && titleEntry.text.includes("群名称") && titleEntry.text.includes("本机") && titleEntry.text.includes("未验证") && titleEntry.text.includes("山野计划 · 创作组"), titleEntry);
  await cdp.evaluate("document.getElementById('manage-title').click()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '群名称' && !!document.getElementById('group-title-input') && !!document.getElementById('group-title-save')", 3000);
  const titleEditor = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, value:document.getElementById('group-title-input').value, max:document.getElementById('group-title-input').maxLength})");
  check("group_title_editor_prefills_current_and_states_local_only", titleEditor.value === "山野计划 · 创作组" && titleEditor.max === 64 && titleEditor.text.includes("仅保存本机") && titleEditor.text.includes("不会同步") && titleEditor.text.includes("未验证"), titleEditor);
  await cdp.evaluate("(() => { window.__failGroupTitle = true; const i=document.getElementById('group-title-input'); i.value='失败群名'; i.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('group-title-save').click(); })()");
  await cdp.waitFor("document.getElementById('group-title-status').textContent.includes('保存失败')", 4000);
  const titleFailed = await cdp.evaluate("({status:document.getElementById('group-title-status').textContent, value:document.getElementById('group-title-input').value, thread:document.getElementById('thread-name').textContent})");
  check("group_title_save_failure_preserves_input_and_old_title", titleFailed.status.includes("保存失败") && titleFailed.status.includes("IO_ERROR") && titleFailed.value === "失败群名" && titleFailed.thread === "山野计划 · 创作组", titleFailed);
  await cdp.evaluate("(() => { window.__failGroupTitle = false; const i=document.getElementById('group-title-input'); i.value='山野计划 · 实拍组'; i.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('group-title-save').click(); })()");
  await cdp.waitFor("document.getElementById('group-title-status').textContent.includes('已保存') && document.getElementById('thread-name').textContent === '山野计划 · 实拍组'", 5000);
  const titleSaved = await cdp.evaluate("({status:document.getElementById('group-title-status').textContent, thread:document.getElementById('thread-name').textContent, dialog:document.querySelector('dialog[open]').innerText})");
  check("group_title_save_updates_local_untrusted_title", titleSaved.status.includes("已保存") && titleSaved.thread === "山野计划 · 实拍组" && titleSaved.dialog.includes("本机群名称") && titleSaved.dialog.includes("未验证"), titleSaved);
  const titleCalls = await cdp.evaluate("window.__calls.filter(c => c.method === 'PUT' && /\\/api\\/v1\\/conversations\\/[0-9a-f]{32}\\/title$/.test(c.url)).map(c => ({url:c.url, body:JSON.parse(c.body)}))");
  const successfulTitle = titleCalls[titleCalls.length - 1];
  check("group_title_save_uses_real_title_endpoint_payload", titleCalls.length >= 2 && successfulTitle.url.endsWith("/" + cids.G + "/title") && successfulTitle.body.title === "山野计划 · 实拍组" && typeof successfulTitle.body.operation_id === "string" && successfulTitle.body.operation_id.length > 0, titleCalls);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(120);
  const inboxTitleUpdated = await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${cids.G}"]').innerText`);
  check("group_title_save_updates_inbox_row", inboxTitleUpdated.includes("山野计划 · 实拍组"), inboxTitleUpdated);
  await cdp.evaluate("document.getElementById('info-manage').click()");
  await cdp.waitFor("!!document.getElementById('manage-title')", 3000);
  const titleEntryAfter = await cdp.evaluate("document.getElementById('manage-title').innerText");
  check("group_manage_entry_reflects_updated_title", titleEntryAfter.includes("山野计划 · 实拍组") && titleEntryAfter.includes("本机") && titleEntryAfter.includes("未验证"), titleEntryAfter);
  await cdp.evaluate("document.getElementById('manage-title').click()");
  await cdp.waitFor("!!document.getElementById('group-title-input')", 3000);
  await cdp.evaluate("(() => { const i=document.getElementById('group-title-input'); i.value='取消不改名'; i.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('group-title-cancel').click(); })()");
  await sleep(120);
  const afterTitleCancel = await cdp.evaluate("({thread:document.getElementById('thread-name').textContent, open:!!document.querySelector('dialog[open]')})");
  check("group_title_cancel_does_not_change_title", !afterTitleCancel.open && afterTitleCancel.thread === "山野计划 · 实拍组", afterTitleCancel);

  // 3) Collapse expands middle, reopen restores width
  const widthBefore = await cdp.evaluate(`(() => { const i=document.getElementById('thread-info'); const m=document.querySelector('.message-main'); return {info:i.getBoundingClientRect().width, main:m.getBoundingClientRect().width, expanded:document.getElementById('toggle-info').getAttribute('aria-expanded')}; })()`);
  await cdp.evaluate("document.getElementById('info-close').click()");
  await sleep(120);
  const widthClosed = await cdp.evaluate(`(() => { const i=document.getElementById('thread-info'); const m=document.querySelector('.message-main'); return {infoVisible:i.getBoundingClientRect().width > 0 && getComputedStyle(i).display !== 'none', main:m.getBoundingClientRect().width, expanded:document.getElementById('toggle-info').getAttribute('aria-expanded')}; })()`);
  check("closing_info_panel_expands_message_column", widthBefore.info > 260 && widthBefore.info < 295 && widthClosed.infoVisible === false && widthClosed.main - widthBefore.main >= 240 && widthClosed.expanded === "false", { widthBefore, widthClosed });
  await cdp.evaluate("document.getElementById('toggle-info').click()");
  await sleep(120);
  const widthReopen = await cdp.evaluate(`(() => { const i=document.getElementById('thread-info'); const m=document.querySelector('.message-main'); return {info:i.getBoundingClientRect().width, main:m.getBoundingClientRect().width, expanded:document.getElementById('toggle-info').getAttribute('aria-expanded')}; })()`);
  check("reopening_info_panel_restores_width", widthReopen.info > 260 && Math.abs(widthReopen.main - widthBefore.main) <= 2 && widthReopen.expanded === "true", widthReopen);

  // 4) Shared file row opens matching task, not just the files home
  await cdp.evaluate(`document.querySelector('#info-files .info-file-row[data-transfer-id="${transfers.t1}"]').click()`);
  await cdp.waitFor("document.getElementById('page-files').hidden === false", 3000);
  const fileTarget = await cdp.evaluate(`(() => {
    const card = document.querySelector('#files .file-task[data-transfer-id="${transfers.t1}"]');
    const other = document.querySelector('#files .file-task[data-transfer-id="${transfers.t2}"]');
    return {pageVisible:document.getElementById('page-files').hidden === false, found:!!card, selected:!!(card && card.classList.contains('selected')), focused:!!(card && document.activeElement === card), otherSelected:!!(other && other.classList.contains('selected')), status:document.getElementById('files-message').textContent};
  })()`);
  check("shared_file_row_opens_specific_task", fileTarget.pageVisible && fileTarget.found && fileTarget.selected && fileTarget.focused && fileTarget.otherSelected === false, fileTarget);
  await cdp.evaluate("document.getElementById('nav-messages').click()");
  await selectConv(cids.G);
  await cdp.waitFor("!!document.querySelector('#info-files .info-file-row')", 4000);
  await sleep(100);

  // 5) Announcement open does not confirm; failure, version change, explicit confirm, correction refresh
  const ackCount0 = await cdp.evaluate("window.__calls.filter(c => c.method === 'POST' && c.url.includes('/ack')).length");
  await cdp.evaluate("document.getElementById('notice-strip').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '群公告'", 3000);
  const noticeDialog = await cdp.evaluate(`(() => ({
    text: document.querySelector('dialog[open]').innerText,
    confirm: Array.from(document.querySelectorAll('dialog[open] button')).map(b => ({cls:b.className, text:b.textContent, disabled:b.disabled})),
    ackCalls: window.__calls.filter(c => c.method === 'POST' && c.url.includes('/ack')).length,
  }))()`);
  check("notice_detail_opening_does_not_confirm", noticeDialog.text.includes("本周六 07:30") && noticeDialog.text.includes("第 2 版") && noticeDialog.confirm.some(b => b.text === "确认已知悉第 2 版" && !b.disabled) && noticeDialog.ackCalls === ackCount0, noticeDialog);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(100);
  check("notice_strip_remains_after_closing_detail", (await cdp.evaluate("document.getElementById('notice-strip').hidden")) === false);
  await cdp.evaluate("document.getElementById('nav-notifications').click()");
  await cdp.waitFor("document.getElementById('notice-status').textContent.includes('待确认 1 条')", 3000);
  await cdp.evaluate("document.getElementById('nav-messages').click()");
  await selectConv(cids.G);
  await cdp.waitFor("document.getElementById('notice-strip').hidden === false", 3000);
  await sleep(100);
  // ack failure keeps pending
  await cdp.evaluate("window.__failAck = true; document.getElementById('notice-strip').click();");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.querySelector('dialog[open] .notice-ack')", 3000);
  await cdp.evaluate("document.querySelector('dialog[open] .notice-ack').click()");
  await cdp.waitFor("document.querySelector('dialog[open]').innerText.includes('确认失败')", 3000);
  const ackFailed = await cdp.evaluate("({open:!!document.querySelector('dialog[open]'), text:document.querySelector('dialog[open]').innerText, stripHidden:document.getElementById('notice-strip').hidden})");
  check("notice_ack_failure_stays_pending_with_retry", ackFailed.open && ackFailed.text.includes("确认失败") && ackFailed.text.includes("确认已知悉第 2 版") && ackFailed.stripHidden === false, ackFailed);
  await cdp.evaluate("window.__failAck = false; document.getElementById('app-dialog-close').click();");
  await sleep(80);
  // ack version conflict refreshes new version and requires explicit re-confirm
  await cdp.evaluate("window.__ackConflictOnce = true; document.getElementById('notice-strip').click();");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.querySelector('dialog[open] .notice-ack')", 3000);
  const ackCountBeforeConflict = await cdp.evaluate("window.__calls.filter(c => c.method === 'POST' && c.url.includes('/ack')).length");
  await cdp.evaluate("document.querySelector('dialog[open] .notice-ack').click()");
  await cdp.waitFor("document.querySelector('dialog[open]') && document.querySelector('dialog[open]').innerText.includes('第 3 版') && document.querySelector('dialog[open]').innerText.includes('08:00')", 5000);
  const afterConflict = await cdp.evaluate(`(() => ({
    text: document.querySelector('dialog[open]').innerText,
    ackCalls: window.__calls.filter(c => c.method === 'POST' && c.url.includes('/ack')).length,
    stripText: document.getElementById('notice-strip').innerText,
    stripHidden: document.getElementById('notice-strip').hidden,
  }))()`);
  check("notice_version_conflict_refetches_and_waits_for_explicit_ack", afterConflict.text.includes("第 3 版") && afterConflict.text.includes("确认已知悉第 3 版") && afterConflict.ackCalls === ackCountBeforeConflict + 1 && afterConflict.stripHidden === false && afterConflict.stripText.includes("08:00"), { afterConflict, before: ackCountBeforeConflict });
  await cdp.evaluate("document.querySelector('dialog[open] .notice-ack').click()");
  await cdp.waitFor("document.getElementById('notice-strip').hidden === true", 4000);
  const acked = await cdp.evaluate(`(() => ({
    dialogText: document.querySelector('dialog[open]') ? document.querySelector('dialog[open]').innerText : '',
    acks: window.__calls.filter(c => c.method === 'POST' && c.url.includes('/ack')).map(c => JSON.parse(c.body)),
    infoAnnouncement: document.getElementById('info-announcement').innerText,
  }))()`);
  const lastAck = acked.acks[acked.acks.length - 1];
  check("notice_explicit_ack_success_updates_strip_and_info", lastAck && lastAck.version === 3 && typeof lastAck.operation_id === "string" && (acked.dialogText.includes("已确认") || acked.infoAnnouncement.includes("已确认")) && acked.infoAnnouncement.includes("第 3 版") && acked.infoAnnouncement.includes("已确认"), acked);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await cdp.evaluate("document.getElementById('nav-notifications').click()");
  await cdp.waitFor("document.getElementById('notice-status').textContent.includes('待确认 0 条')", 3000);
  // publish correction -> version 4 clears ack and must reappear on active conversation
  await cdp.evaluate("document.getElementById('notice-use-conversation').click(); document.getElementById('notice-body').value = '冬季外拍安排（更正）'; document.getElementById('publish-notice').click();");
  await cdp.waitFor("document.getElementById('notice-status').textContent.includes('第 4 版')", 4000);
  await cdp.evaluate("document.getElementById('nav-messages').click()");
  await cdp.waitFor("document.getElementById('notice-strip').hidden === false && document.getElementById('info-announcement').innerText.includes('第 4 版')", 4000);
  const corrected = await cdp.evaluate("({strip:document.getElementById('notice-strip').innerText, announcement:document.getElementById('info-announcement').innerText, pending:document.getElementById('notice-status').textContent})");
  check("notice_correction_refetches_new_version_and_pending", corrected.strip.includes("冬季外拍安排") && corrected.strip.includes("待确认") && corrected.announcement.includes("第 4 版") && corrected.announcement.includes("待我确认"), corrected);

  // 6) Single chat: profile/note/shared files, no group modules; device: status + delivery; no-permission contact
  await selectConv(cids.D);
  await cdp.waitFor("!!document.querySelector('#info-note input')", 4000);
  const directInfo = await cdp.evaluate(`(() => {
    const info = document.getElementById('thread-info');
    const input = info.querySelector('#info-note input');
    return {
      title: (info.querySelector('#info-title') || {}).textContent || '',
      text: info.innerText,
      hasNote: !!input, noteValue: input ? input.value : '',
      hasSave: Array.from(info.querySelectorAll('button')).some(b => b.textContent === '保存备注'),
      rows: Array.from(info.querySelectorAll('#info-files .info-file-row')).map(r => r.getAttribute('data-transfer-id')),
      hasMembers: !!info.querySelector('#info-members'),
      hasManage: !!info.querySelector('#info-manage'),
      hasPrefs: !!info.querySelector('#info-prefs'),
      stripHidden: document.getElementById('notice-strip').hidden,
    };
  })()`);
  check("single_contact_info_has_profile_note_and_shared_file_without_group_modules", directInfo.title === "会话信息" && directInfo.text.includes("联系人") && directInfo.hasNote && directInfo.noteValue === "林知夏" && directInfo.hasSave && directInfo.rows.includes(transfers.td) && directInfo.hasMembers === false && directInfo.hasManage === false && directInfo.hasPrefs === false && directInfo.stripHidden === true, directInfo);
  await cdp.evaluate(`(() => { const input = document.querySelector('#info-note input'); input.value = '张三'; const button = Array.from(document.querySelectorAll('#info-note button')).find(b => b.textContent === '保存备注'); button.click(); })()`);
  await cdp.waitFor("document.getElementById('thread-name').textContent === '张三'", 4000);
  const contactCall = await cdp.evaluate("window.__calls.filter(c => c.method === 'PUT' && c.url.startsWith('/api/v1/contacts/')).map(c => ({url:c.url, body:JSON.parse(c.body)}))");
  check("single_contact_note_save_updates_title", contactCall.length === 1 && contactCall[0].body.display_name === "张三" && contactCall[0].url.includes("21212121212121212121212121212121"), contactCall);
  await selectConv(cids.DEV);
  await cdp.waitFor("!!document.getElementById('info-device')", 4000);
  const deviceInfo = await cdp.evaluate(`(() => {
    const info = document.getElementById('thread-info');
    const send = info.querySelector('#info-device-send');
    return {text:info.innerText, sendText:send ? send.textContent : '', sendDisabled:send ? send.disabled : true, noteInput:!!info.querySelector('#info-note input'), hasMembers:!!info.querySelector('#info-members'), stripHidden:document.getElementById('notice-strip').hidden};
  })()`);
  check("device_info_shows_status_and_delivery_action_without_note", deviceInfo.text.includes("已验证 · 在线状态未知") && deviceInfo.sendText.includes("投送") && deviceInfo.sendDisabled === false && deviceInfo.noteInput === false && deviceInfo.hasMembers === false && deviceInfo.stripHidden === true, deviceInfo);
  await cdp.evaluate("document.getElementById('info-device-send').click()");
  await cdp.waitFor("document.getElementById('options').hidden === false", 3000);
  const deliveryOpened = await cdp.evaluate("({options:document.getElementById('options').hidden === false, target:document.getElementById('send-target-endpoint').value})");
  check("device_delivery_action_opens_real_target_sheet", deliveryOpened.options && deliveryOpened.target === "a1".repeat(16), deliveryOpened);
  await cdp.evaluate("document.getElementById('close-options').click()");
  await selectConv(cids.Dnop);
  await cdp.waitFor("document.getElementById('info-profile') && document.getElementById('info-profile').innerText.includes('No') === false", 2000).catch(() => {});
  await sleep(200);
  const noPermContact = await cdp.evaluate(`(() => { const info=document.getElementById('thread-info'); return {text:info.innerText, noteInput:!!info.querySelector('#info-note input'), save:Array.from(info.querySelectorAll('button')).some(b=>b.textContent==='保存备注'), retry:!!info.querySelector('#info-retry')}; })()`);
  check("contact_without_profile_capability_disables_note_editing", noPermContact.text.includes("联系人资料未开放") && noPermContact.noteInput === false && noPermContact.save === false && noPermContact.retry === false, noPermContact);

  // 7) No shared files and no capability group
  await selectConv(cids.Gno);
  await cdp.waitFor("document.getElementById('info-files') && document.getElementById('info-files').innerText.includes('暂无共享文件')", 4000);
  const noFiles = await cdp.evaluate("({text:document.getElementById('info-files').innerText, rows:document.querySelectorAll('#info-files .info-file-row').length, chips:document.querySelectorAll('#info-members .member-chip').length})");
  check("group_without_shared_files_shows_empty_state", noFiles.text.includes("暂无共享文件") && noFiles.rows === 0 && noFiles.chips === 1, noFiles);
  await selectConv(cids.Gnop);
  await cdp.waitFor("document.getElementById('info-files') && document.getElementById('info-files').innerText.includes('未开放') || document.getElementById('info-files').innerText.includes('未接入')", 4000);
  const noPermGroup = await cdp.evaluate(`(() => {
    const info=document.getElementById('thread-info');
    const ann=info.querySelector('#info-announcement');
    const manage=info.querySelector('#info-manage');
    return {
      membersText:(info.querySelector('#info-members')||{}).innerText||'',
      chips:info.querySelectorAll('#info-members .member-chip').length,
      membersAll:(info.querySelector('#info-members-all')||{disabled:true}).disabled,
      announcementText:ann?ann.innerText:'', announcementDisabled:ann?ann.disabled:true,
      manageDisabled:manage?manage.disabled:true,
      filesText:(info.querySelector('#info-files')||{}).innerText||'',
      rows:info.querySelectorAll('#info-files .info-file-row').length,
      text:info.innerText,
    };
  })()`);
  check("group_without_capabilities_marks_modules_unavailable", noPermGroup.membersText.includes("未开放") && noPermGroup.chips === 0 && noPermGroup.membersAll === true && noPermGroup.announcementText.includes("未开放") && noPermGroup.announcementDisabled === true && noPermGroup.manageDisabled === true && (noPermGroup.filesText.includes("未接入") || noPermGroup.filesText.includes("未开放")) && noPermGroup.rows === 0, noPermGroup);

  // 8) Detail load failure + retry
  await selectConv(cids.Gfail);
  await cdp.waitFor("!!document.querySelector('#info-retry')", 4000);
  const failState = await cdp.evaluate("({text:document.getElementById('thread-info').innerText, retryText:document.getElementById('info-retry').textContent, stripHidden:document.getElementById('notice-strip').hidden, hasMembers:!!document.querySelector('#info-members')})");
  check("detail_load_failure_shows_retry_without_stale_group_data", failState.text.includes("资料读取失败") && failState.retryText.includes("重试") && failState.stripHidden === true && failState.hasMembers === false && !failState.text.includes("山野计划"), failState);
  await cdp.evaluate("window.__failDetail[window.__v04.cids.Gfail] = false; document.getElementById('info-retry').click();");
  await cdp.waitFor("!!document.querySelector('#info-members .member-chip')", 4000);
  const recovered = await cdp.evaluate("({text:document.getElementById('thread-info').innerText, chips:document.querySelectorAll('#info-members .member-chip').length, retry:!!document.getElementById('info-retry')})");
  check("detail_retry_recovers_group_info", recovered.chips === 1 && recovered.text.includes("群成员") && recovered.text.includes("乐阳") && recovered.retry === false, recovered);

  // 9) Rapid conversation switch: late detail response must not overwrite current thread
  await cdp.evaluate("window.__holdDetail[window.__v04.cids.G] = true;");
  await selectConv(cids.G);
  await sleep(120);
  await selectConv(cids.G2);
  await cdp.waitFor("document.getElementById('thread-name') && document.getElementById('info-members') && document.getElementById('info-members').innerText.includes('群成员') && document.getElementById('thread-info').innerText.includes('乐阳')", 4000);
  await cdp.evaluate(`(() => { const rs = (window.__detailResolvers[window.__v04.cids.G] || []).splice(0); rs.forEach(r => r()); window.__holdDetail[window.__v04.cids.G] = false; })()`);
  await sleep(300);
  const late = await cdp.evaluate(`(() => { const info=document.getElementById('thread-info'); return {threadName:document.getElementById('thread-name').textContent, text:info.innerText, stripHidden:document.getElementById('notice-strip').hidden, hasG:info.innerText.includes('顾言') || info.innerText.includes('山野计划'), hasG2:info.innerText.includes('乐阳')}; })()`);
  check("late_detail_response_does_not_overwrite_current_conversation", late.threadName === "第二群组" && late.hasG2 && !late.hasG && late.stripHidden === true, late);
  // group with no files should not keep old transfer rows
  await selectConv(cids.G2);
  await cdp.waitFor("document.getElementById('info-files').innerText.includes('暂无共享文件')", 3000);
  const g2Files = await cdp.evaluate("({rows:document.querySelectorAll('#info-files .info-file-row').length, text:document.getElementById('info-files').innerText})");
  check("rapid_switch_clears_previous_files_and_notice_strip", g2Files.rows === 0 && g2Files.text.includes("暂无共享文件") && (await cdp.evaluate("document.getElementById('notice-strip').hidden")) === true, g2Files);

  // 10) Narrow drawer can open and return/close with focus restoration
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 900, height: 700, deviceScaleFactor: 1, mobile: false });
  await sleep(150);
  const narrowClosed = await cdp.evaluate("(() => { const i=document.getElementById('thread-info'); return {display:getComputedStyle(i).display, expanded:document.getElementById('toggle-info').getAttribute('aria-expanded')}; })()");
  await cdp.evaluate("document.getElementById('toggle-info').click()");
  await sleep(150);
  const narrowOpen = await cdp.evaluate(`(() => { const i=document.getElementById('thread-info'); const r=i.getBoundingClientRect(); return {visible:r.width>0 && r.height>0 && getComputedStyle(i).display!=='none', position:getComputedStyle(i).position, left:r.left, right:r.right, viewport:window.innerWidth, expanded:document.getElementById('toggle-info').getAttribute('aria-expanded')}; })()`);
  await cdp.evaluate("document.getElementById('info-close').click()");
  await sleep(150);
  const narrowReturn = await cdp.evaluate(`(() => { const i=document.getElementById('thread-info'); const r=i.getBoundingClientRect(); return {visible:r.width>0 && r.height>0 && getComputedStyle(i).display!=='none', focused:document.activeElement === document.getElementById('toggle-info'), expanded:document.getElementById('toggle-info').getAttribute('aria-expanded')}; })()`);
  check("narrow_drawer_opens_as_overlay_and_close_returns_focus", narrowClosed.display === "none" && narrowOpen.visible && narrowOpen.position === "absolute" && narrowOpen.right <= narrowOpen.viewport + 1 && narrowOpen.left >= 0 && narrowOpen.expanded === "true" && narrowReturn.visible === false && narrowReturn.focused === true && narrowReturn.expanded === "false", { narrowClosed, narrowOpen, narrowReturn });

  console.log("V04_INFO_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })) }));
} catch (error) {
  console.log("V04_INFO_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
  try { rmSync(dir, { recursive: true, force: true }); } catch {}
}
