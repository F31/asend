import assert from "node:assert/strict";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { buildV01Page, launchChrome, pressKey, clickAt, prepareSelectedThread } from "./v01_lib.mjs";

const checks = [];
function check(name, condition, detail) {
  checks.push({ name, ok: !!condition, detail });
  if (!condition) throw new Error(name + (detail === undefined ? "" : ": " + (typeof detail === "string" ? detail : JSON.stringify(detail))));
}
const sleep = ms => new Promise(r => setTimeout(r, ms));

const { path, dir } = buildV01Page();
let browser;
try {
  browser = await launchChrome(path, 1440, 900);
  const { cdp } = browser;
  await prepareSelectedThread(cdp);
  const state = async () => cdp.evaluate(`(() => {
    const d = document.querySelector('dialog[open]');
    const ed = document.getElementById('send-text');
    const tl = document.getElementById('timeline');
    const plus = document.getElementById('add-device');
    const pr = plus.getBoundingClientRect();
    return {
      view: document.getElementById('app').getAttribute('data-view'),
      messagesHidden: document.getElementById('page-messages').hidden,
      thread: document.getElementById('thread-name').textContent,
      draft: ed.value,
      scrollTop: tl.scrollTop,
      activeId: document.activeElement ? document.activeElement.id : null,
      activeInDialog: !!(d && d.contains(document.activeElement)),
      plusRect: {x: pr.x, y: pr.y, width: pr.width, height: pr.height},
      dialog: d ? (() => {
        const r = d.getBoundingClientRect();
        const cs = getComputedStyle(d);
        const rows = Array.from(d.querySelectorAll('.entry')).map(btn => ({
          title: btn.querySelector('.a > div')?.textContent || '',
          sub: btn.querySelector('.a .sub')?.textContent || '',
          disabled: !!btn.disabled,
          ariaDisabled: btn.getAttribute('aria-disabled'),
          tile: !!btn.querySelector('.tile'),
          unavailable: !!btn.querySelector('.entry-status'),
          statusText: btn.querySelector('.entry-status')?.textContent || '',
        }));
        const titleNode = document.getElementById(d.getAttribute('aria-labelledby') || '');
        return {
          title: titleNode ? titleNode.textContent : '',
          ariaLabelledby: d.getAttribute('aria-labelledby'),
          modal: d.matches(':modal'),
          rows,
          width: r.width, height: r.height, left: r.left, right: r.right, top: r.top, bottom: r.bottom,
          padding: cs.padding, borderRadius: cs.borderRadius, maxHeight: cs.maxHeight, overflowY: cs.overflowY,
          scrollHeight: d.scrollHeight, clientHeight: d.clientHeight, scrollWidth: d.scrollWidth, clientWidth: d.clientWidth,
          closeLabel: d.querySelector('button[aria-label="关闭"]')?.getAttribute('aria-label') || '',
        };
      })() : null,
      dialogs: document.querySelectorAll('dialog').length,
      optionsHidden: document.getElementById('options').hidden,
      deviceConnectHidden: document.getElementById('device-connect').hidden,
      nearbyHidden: document.getElementById('nearby-list').hidden,
      nearbyStatus: document.getElementById('nearby-status').textContent,
      calls: window.__calls.map(c => ({method:c.method, url:c.url})),
    };
  })()`);
  const mutating = s => s.calls.filter(c => c.method !== "GET" && !(c.method === "POST" && c.url === "/api/v1/nearby/scan"));

  const before = await state();
  check("setup_selected_conversation_a", before.view === "messages" && before.draft === "合成草稿 V01" && before.thread.startsWith("设备 a1"), before);
  check("setup_scroll_away_from_bottom", await cdp.evaluate("document.getElementById('timeline').scrollHeight > document.getElementById('timeline').clientHeight && document.getElementById('timeline').scrollTop + document.getElementById('timeline').clientHeight < document.getElementById('timeline').scrollHeight - 20"), await cdp.evaluate("({scrollTop:document.getElementById('timeline').scrollTop,scrollHeight:document.getElementById('timeline').scrollHeight,clientHeight:document.getElementById('timeline').clientHeight})"));
  const baselineMutations = mutating(before).length;
  const baselineCalls = before.calls.length;

  // Keyboard open (Enter) while focus is on +.
  await cdp.evaluate("document.getElementById('add-device').focus()");
  check("plus_button_focused", (await state()).activeId === "add-device", await state());
  await pressKey(cdp, "Enter", "Enter", 13);
  await sleep(250);
  const opened = await state();
  check("keyboard_plus_stays_on_messages", opened.view === "messages" && opened.messagesHidden === false, opened);
  check("keyboard_plus_opens_titled_dialog", opened.dialog && opened.dialog.title === "新建与连接" && opened.dialog.modal, opened.dialog);
  check("dialog_has_accessible_name", !!opened.dialog?.ariaLabelledby && opened.dialog.title === "新建与连接", opened.dialog);
  check("focus_moves_inside_dialog", opened.activeInDialog, { activeId: opened.activeId });
  check("focus_is_sensible_inside_dialog", !!opened.activeId && ["app-dialog-close", "create-relay"].includes(opened.activeId), { activeId: opened.activeId });
  check("exactly_one_modal_dialog", opened.dialogs === 1 && opened.dialog.modal, { dialogs: opened.dialogs });

  const ax = await cdp.send("Accessibility.getFullAXTree");
  const dialogAx = ax.nodes.find(n => n.role?.value === "dialog" && !n.ignored);
  check("accessible_dialog_name_in_ax_tree", dialogAx && dialogAx.name?.value === "新建与连接", dialogAx?.name?.value);
  check("dialog_dimensions_match_prototype", Math.abs(opened.dialog.width - 440) <= 1 && opened.dialog.padding === "22px" && opened.dialog.borderRadius === "20px" && parseFloat(opened.dialog.maxHeight) <= 0.91 * 900 + 1, opened.dialog);
  check("dialog_has_close_button", opened.dialog.closeLabel === "关闭", opened.dialog.closeLabel);
  check("create_rows_match_prototype_order", opened.dialog.rows.map(r => r.title).join("|") === "扫一扫|设备接力|添加联系人|添加设备|发起群聊|快速组队|加入群组|面对面传输|添加智能助手", opened.dialog.rows);
  check("first_two_rows_use_tiles", opened.dialog.rows[0].tile && opened.dialog.rows[1].tile && opened.dialog.rows.slice(2).every(r => !r.tile), opened.dialog.rows.map(r => ({title:r.title,tile:r.tile})));
  const available = opened.dialog.rows.filter(r => !r.disabled).map(r => r.title);
  check("only_existing_flows_available", available.join("|") === "设备接力|添加设备", available);
  const unavailable = opened.dialog.rows.filter(r => r.disabled);
  check("unavailable_rows_disabled_and_marked", unavailable.length === 7 && unavailable.every(r => r.statusText === "未实现" && r.unavailable && r.sub.length > 0), unavailable);
  check("open_dialog_issues_no_write", mutating(opened).length === baselineMutations && opened.calls.length === baselineCalls, { before: baselineCalls, after: opened.calls.length });

  // Background must not be interactive: hit-testing and a real pointer click on nav-devices
  // behind the modal must not activate navigation (prototype overlay closes on backdrop click).
  const navRect = await cdp.evaluate("(() => { const r = document.getElementById('nav-devices').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()");
  const navHit = await cdp.evaluate(`(() => { const el = document.elementFromPoint(${navRect.x}, ${navRect.y}); return el ? {id: el.id, tag: el.tagName} : null; })()`);
  check("background_hit_test_blocked_while_modal_open", !navHit || navHit.id !== "nav-devices", navHit);
  await clickAt(cdp, navRect.x, navRect.y);
  await sleep(180);
  let afterBackgroundClick = await state();
  check("background_click_does_not_activate_navigation", afterBackgroundClick.view === "messages" && afterBackgroundClick.messagesHidden === false, { view: afterBackgroundClick.view });
  check("background_click_focus_not_on_background", afterBackgroundClick.activeId !== "nav-devices", { activeId: afterBackgroundClick.activeId });
  if (!afterBackgroundClick.dialog) {
    check("backdrop_close_restores_state_and_plus_focus", afterBackgroundClick.activeId === "add-device" && afterBackgroundClick.draft === before.draft && Math.abs(afterBackgroundClick.scrollTop - before.scrollTop) <= 2 && mutating(afterBackgroundClick).length === baselineMutations, { activeId: afterBackgroundClick.activeId, scrollTop: afterBackgroundClick.scrollTop });
    await cdp.evaluate("document.getElementById('add-device').click()");
    await cdp.waitFor("!!document.querySelector('dialog[open]')");
  }

  // Disabled row click must not issue requests or close dialog.
  const callsBeforeDisabled = (await state()).calls.length;
  await cdp.evaluate("document.querySelector('dialog[open] .entry').click()");
  await sleep(120);
  const afterDisabled = await state();
  check("disabled_row_click_no_request", afterDisabled.calls.length === callsBeforeDisabled && afterDisabled.dialog, { calls: afterDisabled.calls.length - callsBeforeDisabled });
  check("disabled_row_click_keeps_dialog_open", !!afterDisabled.dialog, afterDisabled.dialog);

  // Escape cancel restores conversation, draft, scroll anchor, focus, and sends no write.
  await pressKey(cdp, "Escape", "Escape", 27);
  await sleep(200);
  const canceled = await state();
  check("escape_closes_dialog", !canceled.dialog, canceled.dialog);
  check("cancel_keeps_messages_and_selection", canceled.view === "messages" && canceled.thread === before.thread, { view: canceled.view, thread: canceled.thread });
  check("cancel_keeps_draft", canceled.draft === before.draft, canceled.draft);
  check("cancel_keeps_scroll_anchor", Math.abs(canceled.scrollTop - before.scrollTop) <= 2, { before: before.scrollTop, after: canceled.scrollTop });
  check("cancel_restores_plus_focus", canceled.activeId === "add-device", canceled.activeId);
  check("cancel_issues_no_write", mutating(canceled).length === baselineMutations, mutating(canceled).length);

  // Continue editing after cancel, then reopen with Space and close via close button.
  await cdp.evaluate(`(() => {
    const ed = document.getElementById('send-text');
    ed.focus(); ed.value = '合成草稿 V01 继续'; ed.dispatchEvent(new Event('input', {bubbles:true}));
  })()`);
  await cdp.waitFor("window.__calls.some(c => c.method === 'PUT' && c.url.indexOf('/draft') >= 0 && c.body && c.body.indexOf('继续') >= 0)", 2500);
  const edited = await state();
  check("can_continue_editing_after_cancel", edited.draft === "合成草稿 V01 继续" && mutating(edited).length === baselineMutations + 1, { draft: edited.draft, mutations: mutating(edited).length });
  const baseline2 = mutating(edited).length;
  await cdp.evaluate("document.getElementById('add-device').focus()");
  await pressKey(cdp, "Space", "Space", 32);
  await sleep(220);
  const reopened = await state();
  check("space_reopens_dialog", reopened.view === "messages" && reopened.dialog && reopened.dialog.title === "新建与连接" && reopened.dialogs === 1, reopened.dialog);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(180);
  const closedByButton = await state();
  check("close_button_restores_focus_and_state", !closedByButton.dialog && closedByButton.activeId === "add-device" && closedByButton.draft === "合成草稿 V01 继续" && Math.abs(closedByButton.scrollTop - before.scrollTop) <= 2, { activeId: closedByButton.activeId, draft: closedByButton.draft, scrollTop: closedByButton.scrollTop });
  check("close_button_issues_no_write", mutating(closedByButton).length === baseline2, mutating(closedByButton).length);

  // Available action: device relay opens existing relay flow without write.
  await cdp.evaluate("document.getElementById('add-device').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]')");
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(b => b.querySelector('.a > div').textContent === '设备接力').click()");
  await sleep(220);
  const relay = await state();
  check("device_relay_opens_existing_flow", !relay.dialog && relay.view === "messages" && relay.optionsHidden === false, { view: relay.view, optionsHidden: relay.optionsHidden });
  check("device_relay_keeps_draft_and_no_write", relay.draft === "合成草稿 V01 继续" && mutating(relay).length === baseline2, { draft: relay.draft, mutations: mutating(relay).length });
  check("device_relay_focuses_existing_sheet", relay.activeId === "close-options", relay.activeId);
  await cdp.evaluate("document.getElementById('close-options').click()");
  await sleep(100);

  // Add-device subdialog: cancel restores plus focus/state; manual pairing opens existing connect flow.
  await cdp.evaluate("document.getElementById('add-device').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]')");
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(b => b.querySelector('.a > div').textContent === '添加设备').click()");
  await sleep(180);
  const sub = await state();
  check("add_device_subdialog_opens", sub.dialog && sub.dialog.title === "添加设备" && sub.dialog.rows.map(r => r.title).join("|") === "查找附近设备|手动连接与配对", sub.dialog);
  check("add_device_subdialog_rows_available", sub.dialog.rows.every(r => !r.disabled), sub.dialog.rows);
  await pressKey(cdp, "Escape", "Escape", 27);
  await sleep(180);
  const subCanceled = await state();
  check("subdialog_cancel_restores_plus_focus_and_state", !subCanceled.dialog && subCanceled.activeId === "add-device" && subCanceled.draft === "合成草稿 V01 继续" && Math.abs(subCanceled.scrollTop - before.scrollTop) <= 2 && mutating(subCanceled).length === baseline2, { activeId: subCanceled.activeId, scrollTop: subCanceled.scrollTop, mutations: mutating(subCanceled).length });

  await cdp.evaluate("document.getElementById('add-device').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]')");
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(b => b.querySelector('.a > div').textContent === '添加设备').click()");
  await cdp.waitFor("document.querySelector('dialog[open] h2').textContent === '添加设备'");
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(b => b.querySelector('.a > div').textContent === '手动连接与配对').click()");
  await sleep(220);
  const manual = await state();
  check("manual_pairing_opens_existing_connect_flow", !manual.dialog && manual.view === "devices" && manual.deviceConnectHidden === false && manual.activeId === "connect-code" && mutating(manual).length === baseline2, { view: manual.view, connectHidden: manual.deviceConnectHidden, activeId: manual.activeId });

  // Back to messages; nearby discovery opens existing discovery flow (one expected POST scan).
  await cdp.evaluate("document.getElementById('nav-messages').click()");
  await sleep(120);
  await cdp.evaluate("document.getElementById('add-device').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]')");
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(b => b.querySelector('.a > div').textContent === '添加设备').click()");
  await cdp.waitFor("document.querySelector('dialog[open] h2').textContent === '添加设备'");
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(b => b.querySelector('.a > div').textContent === '查找附近设备').click()");
  await sleep(250);
  const nearby = await state();
  check("nearby_add_device_opens_existing_discovery", !nearby.dialog && nearby.view === "directory" && nearby.nearbyHidden === false, { view: nearby.view, nearbyHidden: nearby.nearbyHidden });
  check("nearby_discovery_calls_real_scan_endpoint", nearby.calls.some(c => c.method === "POST" && c.url === "/api/v1/nearby/scan"), nearby.calls.slice(-4));
  await cdp.waitFor("document.getElementById('nearby-status').textContent.includes('发现 1 台附近设备')", 2500);
  check("nearby_discovery_renders_result", (await state()).nearbyStatus.includes("发现 1 台附近设备"), (await state()).nearbyStatus);

  // Negative: nearby scan failure is surfaced honestly, no fake discovery result.
  await cdp.evaluate("document.getElementById('nav-messages').click()");
  await sleep(120);
  await cdp.evaluate("window.__failNearby = true");
  await cdp.evaluate("document.getElementById('add-device').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]')");
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(b => b.querySelector('.a > div').textContent === '添加设备').click()");
  await cdp.waitFor("document.querySelector('dialog[open] h2').textContent === '添加设备'");
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(b => b.querySelector('.a > div').textContent === '查找附近设备').click()");
  await sleep(220);
  await cdp.waitFor("document.getElementById('nearby-status').textContent.includes('扫描失败')", 2500);
  const nearbyFailed = await state();
  check("nearby_failure_shows_error_without_fake_result", nearbyFailed.view === "directory" && nearbyFailed.nearbyStatus.includes("扫描失败") && !nearbyFailed.nearbyStatus.includes("发现"), { status: nearbyFailed.nearbyStatus });
  await cdp.evaluate("window.__failNearby = false");

  // Pointer open at 760x700: fits narrow viewport, scrolls inside, restores plus focus.
  await cdp.evaluate("document.getElementById('nav-messages').click()");
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 760, height: 700, deviceScaleFactor: 1, mobile: false });
  await sleep(180);
  await cdp.evaluate("document.getElementById('back-to-list').click()");
  await sleep(120);
  const preNarrow = await state();
  const plus = preNarrow.plusRect;
  await clickAt(cdp, plus.x + plus.width / 2, plus.y + plus.height / 2);
  await sleep(250);
  const narrow = await state();
  check("mouse_plus_opens_dialog_at_760", narrow.dialog && narrow.dialog.title === "新建与连接" && narrow.dialog.modal, narrow.dialog);
  check("narrow_dialog_leaves_margins_and_fits_height", narrow.dialog.left >= 15.5 && narrow.dialog.right <= 760 - 15.5 && narrow.dialog.height <= 700 * 0.91 + 1, { left: narrow.dialog.left, right: narrow.dialog.right, height: narrow.dialog.height });
  check("narrow_dialog_scrolls_without_horizontal_overflow", narrow.dialog.scrollHeight > narrow.dialog.clientHeight && narrow.dialog.scrollWidth <= narrow.dialog.clientWidth + 1 && ["auto", "scroll"].includes(narrow.dialog.overflowY), { scrollHeight: narrow.dialog.scrollHeight, clientHeight: narrow.dialog.clientHeight, scrollWidth: narrow.dialog.scrollWidth, clientWidth: narrow.dialog.clientWidth, overflowY: narrow.dialog.overflowY });
  await pressKey(cdp, "Escape", "Escape", 27);
  await sleep(180);
  const narrowClosed = await state();
  check("narrow_cancel_restores_plus_focus_and_draft", !narrowClosed.dialog && narrowClosed.activeId === "add-device" && narrowClosed.draft === "合成草稿 V01 继续", { activeId: narrowClosed.activeId, draft: narrowClosed.draft });
  check("narrow_keeps_selected_conversation", narrowClosed.thread === before.thread, { thread: narrowClosed.thread });

  console.log("V01_BEHAVIOR_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })) }));
} catch (error) {
  console.log("V01_BEHAVIOR_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
  try { rmSync(dir, { recursive: true, force: true }); } catch {}
}
