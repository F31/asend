import { mkdirSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { buildV02Page } from "./v02_lib.mjs";
import { launchChrome, pressKey, clickAt } from "./v01_lib.mjs";

const checks = [];
function check(name, condition, detail) {
  checks.push({ name, ok: !!condition, detail });
  if (!condition) throw new Error(name + (detail === undefined ? "" : ": " + (typeof detail === "string" ? detail : JSON.stringify(detail))));
}
const sleep = ms => new Promise(r => setTimeout(r, ms));

const { path, dir } = buildV02Page();
let browser;
try {
  browser = await launchChrome(path, 1440, 900);
  const { cdp } = browser;
  await cdp.waitFor("document.querySelectorAll('#inbox .thread').length >= 9", 8000);
  await sleep(120);
  const v02 = await cdp.evaluate("window.__v02");
  const cids = v02.cids;

  // 1) Conversation list: shared object presentation, direction/preview, device states, no per-conversation history fetch.
  const list = await cdp.evaluate(`(() => {
    const rows = Array.from(document.querySelectorAll('#inbox .thread')).map(row => {
      const av = row.querySelector('.object-avatar') || row.querySelector('.portrait');
      const r = av ? av.getBoundingClientRect() : null;
      const cs = av ? getComputedStyle(av) : null;
      return {
        cid: row.getAttribute('data-conversation-id'),
        text: row.innerText,
        title: (row.querySelector('strong') || {}).textContent || '',
        subtitle: Array.from(row.querySelectorAll('small')).map(s => s.textContent).join(' | '),
        hasAvatarClass: !!row.querySelector('.object-avatar'),
        isContact: !!row.querySelector('.object-avatar.avatar-contact'),
        isGroup: !!row.querySelector('.object-avatar.avatar-group'),
        isDevice: !!row.querySelector('.object-avatar.avatar-device'),
        isAssistant: !!row.querySelector('.object-avatar.avatar-assistant'),
        radius: cs ? cs.borderRadius : '',
        width: r ? r.width : 0,
        height: r ? r.height : 0,
        svg: !!(av && av.querySelector('svg')),
        badge: (row.querySelector('.badge') || {}).textContent || '',
      };
    });
    return { rows, calls: window.__calls.map(c => ({method:c.method,url:c.url})) };
  })()`);
  const rowByCid = cid => list.rows.find(r => r.cid === cid);
  const contactRow = rowByCid(cids.cidContact);
  const deviceARow = rowByCid(cids.cidDeviceA);
  const deviceERow = rowByCid(cids.cidDeviceE);
  const devicePRow = rowByCid(cids.cidDeviceP);
  const deviceURow = rowByCid(cids.cidDeviceU);
  const groupRow = rowByCid(cids.cidGroup);
  const assistantRow = rowByCid(cids.cidAssistant);
  const contact2Row = rowByCid(cids.cidContact2);
  const expiredWrong = list.rows.find(r => r.text.includes("绑定已过期") && r.subtitle.includes("收到"));
  check("unknown_direction_and_device_state_are_not_misleading", list.rows.length === 9 && !expiredWrong && list.rows.some(r => r.text.includes("绑定已过期")), { expiredWrong, subtitles: list.rows.map(r => r.subtitle) });
  check("list_rows_have_conversation_identity", list.rows.length === 9 && !!contactRow && !!groupRow && !!assistantRow, list.rows.map(r => r.cid));
  const initialHistoryCalls = list.calls.filter(c => c.url.includes("/messages?limit="));
  check("list_does_not_fetch_each_conversation_history", initialHistoryCalls.length <= 1, initialHistoryCalls);
  check("contact_row_uses_circle_avatar", contactRow && contactRow.hasAvatarClass && contactRow.isContact && !contactRow.svg && contactRow.text.length > 0 && Math.abs(contactRow.width - 45) <= 1 && parseFloat(contactRow.radius) >= contactRow.width / 2 - 1, contactRow);
  check("group_row_uses_group_icon_tile", groupRow && groupRow.isGroup && !groupRow.isContact && groupRow.svg && groupRow.radius !== "50%", groupRow);
  check("device_row_uses_device_icon_tile", deviceARow && deviceARow.isDevice && deviceARow.svg && deviceARow.radius !== "50%", deviceARow);
  check("assistant_row_uses_assistant_icon_tile", assistantRow && assistantRow.isAssistant && assistantRow.svg && assistantRow.radius !== "50%", assistantRow);
  check("unnamed_objects_have_distinguishable_titles", contact2Row && deviceERow && contact2Row.title !== deviceERow.title && /[0-9a-f]{4,}/i.test(contact2Row.title) && /[0-9a-f]{4,}/i.test(deviceERow.title), { contact2: contact2Row?.title, deviceE: deviceERow?.title });
  check("device_active_status_is_not_claimed_online", deviceARow && deviceARow.subtitle.includes("已验证") && deviceARow.subtitle.includes("在线状态未知") && !deviceARow.subtitle.includes("在线 ·"), deviceARow?.subtitle);
  check("device_expired_status_is_distinct", deviceERow && deviceERow.subtitle.includes("绑定已过期") && !deviceERow.subtitle.includes("在线状态未知"), deviceERow?.subtitle);
  check("device_pending_status_is_distinct", devicePRow && devicePRow.subtitle.includes("待确认"), devicePRow?.subtitle);
  check("device_unknown_status_is_distinct", deviceURow && deviceURow.subtitle.includes("设备状态未知"), deviceURow?.subtitle);
  check("list_incoming_preview_is_shown", contactRow && contactRow.subtitle.includes("收到") && contactRow.subtitle.includes("路线图已经整理好啦"), contactRow?.subtitle);
  check("list_outgoing_direction_is_shown", deviceARow && deviceARow.subtitle.includes("发出") && deviceARow.subtitle.includes("文本消息"), deviceARow?.subtitle);
  check("list_unknown_direction_never_falls_back_to_received", deviceERow && !deviceERow.text.includes("收到") && deviceERow.subtitle.includes("文本消息"), deviceERow?.subtitle);

  // 2) Open contact conversation A and verify timeline structure, file/media cards, copy actions.
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${cids.cidContact}"]').click()`);
  await cdp.waitFor("document.getElementById('timeline').innerText.includes('复制我')", 5000);
  await cdp.evaluate("Object.defineProperty(navigator, 'clipboard', {value:{writeText: async text => { window.__copied = text; }}, configurable:true})");
  const timeline = await cdp.evaluate(`(() => {
    const tl = document.getElementById('timeline');
    const rows = Array.from(tl.querySelectorAll('.event'));
    const byId = id => rows.find(r => r.getAttribute('data-message-id') === id);
    const summarize = row => row ? ({
      id: row.getAttribute('data-message-id'),
      text: row.innerText,
      meta: (row.querySelector('.message-meta') || {}).textContent || '',
      sender: (row.querySelector('.message-sender') || {}).textContent || '',
      time: (row.querySelector('.message-time') || {}).textContent || '',
      body: (row.querySelector('.message-body') || {}).textContent || '',
      status: (row.querySelector('.message-status') || {}).textContent || '',
      requirement: (row.querySelector('.delivery-requirement') || {}).textContent || '',
      result: (row.querySelector('.delivery-result') || {}).textContent || '',
      unread: (row.querySelector('.message-unread') || {}).textContent || '',
      bodyWhiteSpace: row.querySelector('.message-body') ? getComputedStyle(row.querySelector('.message-body')).whiteSpace : '',
      bodyOverflowWrap: row.querySelector('.message-body') ? getComputedStyle(row.querySelector('.message-body')).overflowWrap : '',
      media: !!row.querySelector('.media-placeholder'),
      mediaText: (row.querySelector('.media-placeholder') || {}).textContent || '',
      mediaWidth: row.querySelector('.message-media') ? row.querySelector('.message-media').getBoundingClientRect().width : 0,
      hasImg: !!row.querySelector('img'),
      fileCard: !!row.querySelector('.file-card'),
      fileMain: (row.querySelector('.file-card-body') || {}).textContent || '',
      fileDiagnostic: (row.querySelector('.file-diagnostics') || {}).textContent || '',
      fileActions: Array.from(row.querySelectorAll('.file-card button')).map(b => b.textContent),
      actionsButton: !!row.querySelector('.message-actions'),
    }) : null;
    const days = Array.from(tl.querySelectorAll('.timeline-day')).map(d => d.textContent);
    const msg1 = summarize(byId(${JSON.stringify("01".repeat(16))}));
    const msg2 = summarize(byId(${JSON.stringify("02".repeat(16))}));
    const msg3 = summarize(byId(${JSON.stringify("03".repeat(16))}));
    const msg4 = summarize(byId(${JSON.stringify("04".repeat(16))}));
    const msg5 = summarize(byId(${JSON.stringify("05".repeat(16))}));
    const msg6 = summarize(byId(${JSON.stringify("06".repeat(16))}));
    return { count: rows.length, days, msg1, msg2, msg3, msg4, msg5, msg6, overflowX: tl.scrollWidth > tl.clientWidth + 1 };
  })()`);
  check("timeline_renders_all_messages_and_day_dividers", timeline.count === 6 && timeline.days.length === 2 && timeline.days[0] !== timeline.days[1], { count: timeline.count, days: timeline.days });
  check("message_body_is_plain_without_status_or_unread_suffix", timeline.msg1 && timeline.msg1.body === ("第一行\n第二行 " + "x".repeat(140)) && !timeline.msg1.body.includes("要求") && !timeline.msg1.body.includes("未读") && !timeline.msg1.body.includes("已送达"), timeline.msg1);
  check("message_meta_separates_sender_and_short_time", timeline.msg1 && timeline.msg1.sender === "林知夏" && /^\d{2}:\d{2}$/.test(timeline.msg1.time), { sender: timeline.msg1?.sender, time: timeline.msg1?.time });
  check("message_status_separates_requirement_result_and_unread", timeline.msg1 && timeline.msg1.requirement.includes("要求接受回执") && timeline.msg1.result.includes("已送达") && timeline.msg1.unread.includes("未读"), { requirement: timeline.msg1?.requirement, result: timeline.msg1?.result, unread: timeline.msg1?.unread });
  check("partial_multi_target_delivery_is_not_all_success", timeline.msg2 && timeline.msg2.body === "收到，已处理" && timeline.msg2.requirement.includes("要求投递回执") && timeline.msg2.result.includes("部分完成") && timeline.msg2.result.includes("1/2") && !timeline.msg2.result.includes("全部送达") && !timeline.msg2.result.includes("2/2"), timeline.msg2);
  check("long_text_wraps_without_horizontal_overflow", timeline.msg1 && (timeline.msg1.bodyWhiteSpace === "pre-wrap" || timeline.msg1.bodyWhiteSpace === "pre-line") && (timeline.msg1.bodyOverflowWrap === "anywhere" || timeline.msg1.bodyOverflowWrap === "break-word") && timeline.overflowX === false, { whiteSpace: timeline.msg1?.bodyWhiteSpace, overflowWrap: timeline.msg1?.bodyOverflowWrap, overflowX: timeline.overflowX });
  check("media_without_preview_shows_safe_placeholder", timeline.msg3 && timeline.msg3.media && timeline.msg3.mediaText.includes("图片消息") && timeline.msg3.mediaText.includes("本地预览未授权") && !timeline.msg3.hasImg && timeline.msg3.mediaWidth <= 345 + 1, timeline.msg3);
  check("known_file_reference_renders_task_card", timeline.msg4 && timeline.msg4.fileCard && timeline.msg4.fileMain.includes("文件名待获取") && timeline.msg4.fileMain.includes("12.1 KB") && timeline.msg4.fileMain.includes("已就绪") && timeline.msg4.fileMain.includes("进度待获取") && timeline.msg4.fileActions.some(t => t.includes("查看文件任务")) && timeline.msg4.fileDiagnostic.includes(v02.knownTransfer) && !timeline.msg4.fileMain.includes(v02.knownTransfer), timeline.msg4);
  check("unknown_file_reference_shows_pending_info_and_diagnostics", timeline.msg5 && timeline.msg5.fileCard && timeline.msg5.fileMain.includes("文件信息待获取") && !timeline.msg5.fileMain.includes("文件名待获取") && timeline.msg5.fileDiagnostic.includes(v02.unknownTransfer) && !timeline.msg5.fileActions.some(t => t.includes("查看文件任务")), timeline.msg5);
  check("copy_action_copies_plain_body_without_status", timeline.msg6 && timeline.msg6.actionsButton, timeline.msg6);

  // Message actions: copy enabled, quote/recall/summary disabled and marked; copy uses exact plain body.
  await cdp.evaluate(`document.querySelector('#timeline .event[data-message-id="${"06".repeat(16)}"] .message-actions').click()`);
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '消息操作'", 3000);
  const actionRows = await cdp.evaluate(`Array.from(document.querySelectorAll('dialog[open] .entry')).map(b => ({title:b.querySelector('.a > div').textContent, disabled:b.disabled, sub:(b.querySelector('.a .sub')||{}).textContent||'', badge:(b.querySelector('.entry-status')||{}).textContent||''}))`);
  check("message_actions_only_copy_available", actionRows.length === 4 && !actionRows[0].disabled && actionRows[0].title.includes("复制") && actionRows.slice(1).every(r => r.disabled && r.badge === "未实现"), actionRows);
  const callsBeforeCopy = await cdp.evaluate("window.__calls.length");
  await cdp.evaluate("document.querySelector('dialog[open] .entry').click()");
  await cdp.waitFor("!document.querySelector('dialog[open]')", 3000);
  await sleep(100);
  const copied = await cdp.evaluate("window.__copied");
  check("copy_writes_exact_body_not_status", copied === "复制我", copied);
  check("copy_action_issues_no_write", (await cdp.evaluate("window.__calls.length")) === callsBeforeCopy, { before: callsBeforeCopy, after: await cdp.evaluate("window.__calls.length") });

  // 3) Toolbar: icon buttons with accessible names; connection params only in secondary sheet.
  const tools = await cdp.evaluate(`(() => {
    const buttons = Array.from(document.querySelectorAll('.composer .tools > button'));
    return buttons.map(b => ({id:b.id, label:b.getAttribute('aria-label') || '', title:b.getAttribute('title') || '', text:b.textContent.trim(), svg:!!b.querySelector('svg')}));
  })()`);
  check("composer_tools_are_icon_buttons_with_accessible_names", tools.length === 3 && tools.map(t => t.label).join("|") === "文件|设备接力|更多" && tools.every(t => t.svg && t.text === ""), tools);
  check("composer_primary_tools_hide_connection_params", !tools.some(t => t.text.includes("选择设备") || t.text.includes("连接设置") || t.label.includes("连接设置")), tools);
  await cdp.evaluate("document.getElementById('configure').click()");
  await cdp.waitFor("document.getElementById('options').hidden === false", 2000);
  const options = await cdp.evaluate("({hidden:document.getElementById('options').hidden, advancedOpen:document.getElementById('advanced').open, hasDomain:!!document.getElementById('send-local-domain'), title:document.getElementById('send-title').textContent})");
  check("more_opens_secondary_connection_sheet", options.hidden === false && options.advancedOpen === true && options.hasDomain, options);
  await cdp.evaluate("document.getElementById('close-options').click()");
  await sleep(100);

  // 4) Composer: IME Enter, Shift+Enter, failure keeps draft, double-click one send.
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${cids.cidDeviceA}"]').click()`);
  await cdp.waitFor("document.querySelector('#timeline .event') === null || !document.getElementById('timeline').innerText.includes('复制我')", 3000);
  await cdp.evaluate(`(() => {
    document.getElementById('send-local-domain').value = ${JSON.stringify(v02.local.domain_id)};
    document.getElementById('send-local-peer').value = ${JSON.stringify(v02.local.peer_id)};
    document.getElementById('send-addr').value = '127.0.0.1:49311';
  })()`);
  await sleep(150);
  const sendReady = await cdp.evaluate("({disabled:document.getElementById('send-button').disabled,target:document.getElementById('send-target-endpoint').value})");
  check("send_target_ready_on_device_conversation", sendReady.disabled === false && sendReady.target === v02.deviceActive.endpoints[0].endpoint_id, sendReady);
  const beforeIme = await cdp.evaluate("window.__sendCalls.length");
  await cdp.evaluate(`(() => {
    const ed = document.getElementById('send-text');
    ed.focus(); ed.value = '中文草稿';
    ed.dispatchEvent(new KeyboardEvent('keydown', {key:'Enter', bubbles:true, cancelable:true, isComposing:true}));
  })()`);
  await sleep(100);
  check("ime_composing_enter_does_not_send", (await cdp.evaluate("window.__sendCalls.length")) === beforeIme && (await cdp.evaluate("document.getElementById('send-text').value")) === "中文草稿", { calls: await cdp.evaluate("window.__sendCalls.length"), value: await cdp.evaluate("document.getElementById('send-text').value") });
  await cdp.evaluate(`document.getElementById('send-text').dispatchEvent(new KeyboardEvent('keydown', {key:'Enter', bubbles:true, cancelable:true, shiftKey:true}))`);
  await sleep(100);
  check("shift_enter_does_not_send", (await cdp.evaluate("window.__sendCalls.length")) === beforeIme, { calls: await cdp.evaluate("window.__sendCalls.length") });

  // Failure keeps draft.
  await cdp.evaluate("window.__failSend = true");
  await cdp.evaluate("(() => { const ed = document.getElementById('send-text'); ed.focus(); ed.value = '失败保留'; })()");
  await pressKey(cdp, "Enter", "Enter", 13);
  await sleep(250);
  const failed = await cdp.evaluate("({calls:window.__sendCalls.length, value:document.getElementById('send-text').value, status:document.getElementById('send-status').textContent})");
  check("send_failure_keeps_draft_and_reports_error", failed.calls === beforeIme + 1 && failed.value === "失败保留" && failed.status.includes("发送失败"), failed);

  // Double click sends once.
  await cdp.evaluate("window.__failSend = false; window.__holdSend = true; window.__sendResolvers = []; window.__sendCalls = []; (() => { const ed = document.getElementById('send-text'); ed.value = '成功发送'; })()");
  await cdp.evaluate("(() => { const b = document.getElementById('send-button'); b.click(); b.click(); })()");
  await sleep(120);
  check("double_click_send_issues_one_request", (await cdp.evaluate("window.__sendCalls.length")) === 1, await cdp.evaluate("window.__sendCalls.length"));
  await cdp.evaluate("window.__sendResolvers.splice(0).forEach(r => r())");
  await sleep(250);
  const sent = await cdp.evaluate("({calls:window.__sendCalls.length, value:document.getElementById('send-text').value, status:document.getElementById('send-status').textContent})");
  check("send_success_clears_editor", sent.calls === 1 && sent.value === "" && sent.status.includes("Delivered"), sent);

  // Draft isolation between conversations.
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${cids.cidContact}"]').click()`);
  await cdp.waitFor("document.getElementById('timeline').innerText.includes('复制我')", 3000);
  await cdp.evaluate(`(() => { const ed = document.getElementById('send-text'); ed.value = '草稿A'; ed.dispatchEvent(new Event('input', {bubbles:true})); })()`);
  await sleep(120);
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${cids.cidContact2}"]').click()`);
  await cdp.waitFor("document.getElementById('timeline').innerText.includes('会话二消息')", 3000);
  const bDraft = await cdp.evaluate("document.getElementById('send-text').value");
  await cdp.evaluate(`(() => { const ed = document.getElementById('send-text'); ed.value = '草稿B'; ed.dispatchEvent(new Event('input', {bubbles:true})); })()`);
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${cids.cidContact}"]').click()`);
  await cdp.waitFor("document.getElementById('timeline').innerText.includes('复制我')", 3000);
  const aDraft = await cdp.evaluate("document.getElementById('send-text').value");
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${cids.cidContact2}"]').click()`);
  await cdp.waitFor("document.getElementById('timeline').innerText.includes('会话二消息')", 3000);
  const bDraft2 = await cdp.evaluate("document.getElementById('send-text').value");
  check("conversation_drafts_and_history_do_not_mix", bDraft === "" && aDraft === "草稿A" && bDraft2 === "草稿B", { bDraft, aDraft, bDraft2 });

  // 5) Scroll anchor on pagination with short/multi-line/file-card mix.
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${cids.cidPaged}"]').click()`);
  await cdp.waitFor("document.getElementById('timeline').innerText.includes('分页消息 24') && document.getElementById('timeline').innerText.includes('分页消息 13')", 5000);
  await sleep(200);
  const initialBottom = await cdp.evaluate("(() => { const t=document.getElementById('timeline'); return {gap:t.scrollHeight-t.scrollTop-t.clientHeight, eventCount:t.querySelectorAll('.event').length, hasFile:!!t.querySelector('.file-card')}; })()");
  check("initial_enter_scrolls_near_bottom_with_mixed_content", initialBottom.eventCount === 12 && initialBottom.hasFile && initialBottom.gap <= 2, initialBottom);
  const targetId = "10".repeat(16);
  await cdp.evaluate(`(() => {
    const t = document.getElementById('timeline');
    const row = t.querySelector('.event[data-message-id="${targetId}"]');
    const top = row.getBoundingClientRect().top - t.getBoundingClientRect().top;
    t.scrollTop += top - 96;
  })()`);
  await sleep(100);
  const anchorBefore = await cdp.evaluate(`(() => {
    const t = document.getElementById('timeline');
    const row = t.querySelector('.event[data-message-id="${targetId}"]');
    return {top: row.getBoundingClientRect().top - t.getBoundingClientRect().top, scrollTop:t.scrollTop};
  })()`);
  await cdp.evaluate("document.getElementById('load-older').click()");
  await cdp.waitFor("document.getElementById('timeline').innerText.includes('历史消息 1')", 5000);
  await sleep(150);
  const anchorAfter = await cdp.evaluate(`(() => {
    const t = document.getElementById('timeline');
    const row = t.querySelector('.event[data-message-id="${targetId}"]');
    return {top: row ? row.getBoundingClientRect().top - t.getBoundingClientRect().top : null, scrollTop:t.scrollTop, count:t.querySelectorAll('.event').length, hasFile:!!t.querySelector('.file-card'), hidden:document.getElementById('load-older').hidden};
  })()`);
  check("pagination_preserves_first_visible_message_anchor", anchorAfter.top !== null && Math.abs(anchorAfter.top - anchorBefore.top) <= 2 && anchorAfter.count === 24 && anchorAfter.hasFile && anchorAfter.hidden === true, { before: anchorBefore, after: anchorAfter });
  await cdp.evaluate("document.getElementById('refresh').click()");
  await sleep(300);
  const anchorRefreshed = await cdp.evaluate(`(() => {
    const t = document.getElementById('timeline');
    const row = t.querySelector('.event[data-message-id="${targetId}"]');
    return {top: row ? row.getBoundingClientRect().top - t.getBoundingClientRect().top : null, count:t.querySelectorAll('.event').length};
  })()`);
  check("non_bottom_refresh_preserves_message_anchor", anchorRefreshed.top !== null && Math.abs(anchorRefreshed.top - anchorBefore.top) <= 2 && anchorRefreshed.count === 24, { before: anchorBefore, refreshed: anchorRefreshed });

  console.log("V02_MESSAGES_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({name:c.name, ok:c.ok})) }));
} catch (error) {
  console.log("V02_MESSAGES_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
  try { rmSync(dir, { recursive: true, force: true }); } catch {}
}
