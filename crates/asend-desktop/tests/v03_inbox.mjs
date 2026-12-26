import { rmSync } from "node:fs";
import { buildV03Page } from "./v03_lib.mjs";
import { launchChrome, pressKey, clickAt } from "./v01_lib.mjs";

const checks = [];
function check(name, condition, detail) {
  checks.push({ name, ok: !!condition, detail });
  if (!condition) throw new Error(name + (detail === undefined ? "" : ": " + (typeof detail === "string" ? detail : JSON.stringify(detail))));
}
const sleep = ms => new Promise(r => setTimeout(r, ms));
const { path, dir } = buildV03Page();
let browser;
try {
  browser = await launchChrome(path, 1440, 900);
  const { cdp } = browser;
  await cdp.waitFor("document.querySelectorAll('#inbox .thread').length === 3", 8000);
  await cdp.waitFor("document.getElementById('timeline').innerText.includes('筛选保持会话')", 5000);
  await sleep(150);
  const v03 = await cdp.evaluate("v03");
  const cids = v03.cids;
  const rowIds = async () => cdp.evaluate("Array.from(document.querySelectorAll('#inbox .thread')).map(r => r.getAttribute('data-conversation-id'))");
  const state = async () => cdp.evaluate(`(() => {
    const btn = document.getElementById('inbox-load-more');
    const scope = document.getElementById('inbox-search-scope');
    const status = document.getElementById('inbox-load-more-status');
    return {
      rows: Array.from(document.querySelectorAll('#inbox .thread')).map(r => r.getAttribute('data-conversation-id')),
      rowTexts: Array.from(document.querySelectorAll('#inbox .thread')).map(r => r.innerText),
      loadMoreHidden: btn ? btn.hidden : null,
      loadMoreDisabled: btn ? btn.disabled : null,
      loadMoreText: btn ? btn.textContent : null,
      scopeHidden: scope ? scope.hidden : null,
      scopeText: scope ? scope.textContent : null,
      loadStatus: status ? status.textContent : '',
      status: document.getElementById('inbox-status').textContent,
      unreadTab: document.getElementById('inbox-unread').textContent,
      thread: document.getElementById('thread-name').textContent,
      draft: document.getElementById('send-text').value,
      timeline: document.getElementById('timeline').innerText,
      calls: window.__calls.map(c => ({method:c.method,url:c.url})),
      activeId: document.activeElement ? document.activeElement.id : null,
    };
  })()`);
  let s = await state();
  const firstPageCalls = s.calls.filter(c => c.url.includes("/api/v1/inbox?"));
  // Red check: current UI ignores next_cursor/has_more and has no load-more control.
  check("inbox_list_pagination_controls_exist", s.loadMoreHidden === false && s.loadMoreText === "加载更多", { hidden: s.loadMoreHidden, text: s.loadMoreText, rows: s.rows });
  check("inbox_initial_request_uses_real_filter_and_totals", firstPageCalls.some(c => c.url === "/api/v1/inbox?filter=all") && s.status.includes("会话 5") && s.status.includes("未读消息 2") && s.unreadTab.includes("2"), { calls: firstPageCalls, status: s.status, unreadTab: s.unreadTab });
  check("contact_group_assistant_filters_remain_unavailable", await cdp.evaluate("(() => { const bs = Array.from(document.querySelectorAll('.scope button')); const unavailable = bs.filter(b => ['联系人','群组','助手'].includes(b.textContent.trim())); return unavailable.length === 3 && unavailable.every(b => b.disabled && (b.title || '').includes('未接入')); })()"), await cdp.evaluate("Array.from(document.querySelectorAll('.scope button')).map(b => ({t:b.textContent.trim(), disabled:b.disabled, title:b.title}))"));

  // Write a synthetic draft on selected A; filtering must keep active conversation and draft.
  await cdp.evaluate(`(() => { const ed = document.getElementById('send-text'); ed.value = '筛选草稿'; ed.dispatchEvent(new Event('input', {bubbles:true})); })()`);
  await cdp.waitFor("window.__calls.some(c => c.method === 'PUT' && c.url.includes('/draft'))", 2500);
  s = await state();
  check("setup_selected_conversation_and_draft", s.thread === "林知夏" && s.draft === "筛选草稿" && s.rows.join("|") === [cids.A,cids.B,cids.C].join("|"), { thread: s.thread, draft: s.draft, rows: s.rows });

  // Search scope over loaded items only while has_more.
  await cdp.evaluate("(() => { const q=document.getElementById('quick-filter'); q.value='林'; q.dispatchEvent(new Event('input', {bubbles:true})); })()");
  await sleep(80);
  s = await state();
  check("search_scope_marks_loaded_only_when_more_pages", s.scopeHidden === false && s.scopeText.includes("搜索范围") && s.scopeText.includes("仅覆盖已加载") && s.scopeText.includes("3") && s.scopeText.includes("5"), { scopeHidden: s.scopeHidden, scopeText: s.scopeText });
  await cdp.evaluate("(() => { const q=document.getElementById('quick-filter'); q.value=''; q.dispatchEvent(new Event('input', {bubbles:true})); })()");
  await sleep(80);
  s = await state();
  check("search_scope_hidden_without_query", s.scopeHidden === true && s.rows.length === 3, { scopeHidden: s.scopeHidden, rows: s.rows });

  // Late old-filter response must not overwrite the newly selected filter.
  await cdp.evaluate("window.__holdFilters.unread = true");
  await cdp.evaluate("document.getElementById('inbox-unread').click()");
  await sleep(100);
  await cdp.evaluate("document.getElementById('inbox-all').click()");
  await sleep(100);
  const beforeRelease = await state();
  await cdp.evaluate("window.__resolvers.splice(0).forEach(r => r())");
  await sleep(180);
  const afterRelease = await state();
  check("late_filter_response_does_not_overwrite_current_filter", beforeRelease.rows.join("|") === [cids.A,cids.B,cids.C].join("|") && afterRelease.rows.join("|") === [cids.A,cids.B,cids.C].join("|") && afterRelease.thread === "林知夏" && afterRelease.draft === "筛选草稿", { before: beforeRelease.rows, after: afterRelease.rows, thread: afterRelease.thread, draft: afterRelease.draft });
  check("late_old_filter_request_was_isolated", afterRelease.calls.some(c => c.url === "/api/v1/inbox?filter=unread"), afterRelease.calls.filter(c => c.url.includes("/inbox")));

  // Unread filter uses real API filter, keeps selected conversation and draft, updates list.
  await cdp.evaluate("window.__holdFilters.unread = false");
  await cdp.evaluate("document.getElementById('inbox-unread').click()");
  await cdp.waitFor("document.querySelectorAll('#inbox .thread').length === 2", 3000);
  await sleep(120);
  s = await state();
  check("unread_filter_uses_real_filter_and_preserves_selection", s.rows.join("|") === [cids.U1,cids.U2].join("|") && s.thread === "林知夏" && s.draft === "筛选草稿" && s.timeline.includes("筛选保持会话") && s.calls.some(c => c.url === "/api/v1/inbox?filter=unread") && s.status.includes("会话 2") && s.status.includes("未读消息 3"), { rows: s.rows, thread: s.thread, draft: s.draft, status: s.status, calls: s.calls.filter(c => c.url.includes("/inbox")) });
  check("unread_selected_tab_marked", await cdp.evaluate("document.getElementById('inbox-unread').className === 'active' && document.getElementById('inbox-all').className === ''"), await cdp.evaluate("({unread:document.getElementById('inbox-unread').className,all:document.getElementById('inbox-all').className})"));

  // Devices filter uses real API filter. Click first time.
  await cdp.evaluate("document.getElementById('inbox-devices').click()");
  await cdp.waitFor("document.querySelectorAll('#inbox .thread').length === 2 && document.querySelector('#inbox .thread').innerText.includes('设备')", 3000);
  await sleep(120);
  s = await state();
  check("devices_filter_uses_real_filter_and_preserves_selection", s.rows.join("|") === [cids.D1,cids.D2].join("|") && s.thread === "林知夏" && s.draft === "筛选草稿" && s.calls.some(c => c.url === "/api/v1/inbox?filter=devices") && s.status.includes("会话 2") && s.status.includes("未读消息 0"), { rows: s.rows, thread: s.thread, draft: s.draft, status: s.status });

  // Back to all uses cached separate state without duplicates and still has page 1 cursor.
  await cdp.evaluate("document.getElementById('inbox-all').click()");
  await cdp.waitFor("document.querySelectorAll('#inbox .thread').length === 3", 3000);
  await sleep(120);
  s = await state();
  check("switch_back_all_has_no_duplicates_and_preserves_state", s.rows.join("|") === [cids.A,cids.B,cids.C].join("|") && new Set(s.rows).size === s.rows.length && s.thread === "林知夏" && s.draft === "筛选草稿" && s.loadMoreHidden === false, { rows: s.rows, hidden: s.loadMoreHidden, thread: s.thread, draft: s.draft });

  // Next page failure keeps list and cursor, allows keyboard retry; page 2 deduplicates duplicate C.
  await cdp.evaluate("window.__failNextPage = true");
  await cdp.evaluate("document.getElementById('inbox-load-more').focus()");
  await pressKey(cdp, "Enter", "Enter", 13);
  await cdp.waitFor("document.getElementById('inbox-load-more-status').textContent.includes('加载更多失败')", 3000);
  s = await state();
  check("next_page_failure_keeps_list_and_retry_enabled", s.rows.length === 3 && s.rows.join("|") === [cids.A,cids.B,cids.C].join("|") && s.loadStatus.includes("加载更多失败") && s.loadStatus.includes("已保留当前列表") && s.loadMoreHidden === false && s.loadMoreDisabled === false && s.loadMoreText.includes("重试"), { rows: s.rows, loadStatus: s.loadStatus, hidden: s.loadMoreHidden, disabled: s.loadMoreDisabled, text: s.loadMoreText });
  const failCalls = s.calls.filter(c => c.url.includes("/inbox?") && c.url.includes("before_ms="));
  check("next_page_request_pairs_filter_and_cursor", failCalls.length >= 1 && failCalls[failCalls.length - 1].url.includes("filter=all") && failCalls[failCalls.length - 1].url.includes("before_ms=5000") && failCalls[failCalls.length - 1].url.includes("before_id=" + cids.C), failCalls);
  await cdp.evaluate("window.__failNextPage = false");
  await cdp.evaluate("document.getElementById('inbox-load-more').focus()");
  await pressKey(cdp, "Enter", "Enter", 13);
  await cdp.waitFor("document.querySelectorAll('#inbox .thread').length === 5", 4000);
  await sleep(150);
  s = await state();
  const expectedAll = [cids.A,cids.B,cids.C,cids.D,cids.E];
  check("second_page_loads_dedup_and_hides_load_more", s.rows.length === 5 && new Set(s.rows).size === 5 && expectedAll.every(id => s.rows.includes(id)) && s.loadMoreHidden === true && s.loadStatus === "" && s.thread === "林知夏" && s.draft === "筛选草稿", { rows: s.rows, hidden: s.loadMoreHidden, status: s.loadStatus, thread: s.thread, draft: s.draft });
  const okCalls = s.calls.filter(c => c.url.includes("/inbox?") && c.url.includes("before_ms="));
  check("second_page_retry_same_cursor_and_filter", okCalls.length >= 2 && okCalls[okCalls.length - 1].url === okCalls[okCalls.length - 2].url, { last: okCalls.slice(-2).map(c => c.url) });

  // After all pages loaded, search scope reports all loaded items; switching filters and back keeps pages unique.
  await cdp.evaluate("(() => { const q=document.getElementById('quick-filter'); q.value='会话'; q.dispatchEvent(new Event('input', {bubbles:true})); })()");
  await sleep(80);
  s = await state();
  check("search_scope_reports_all_when_no_more", s.scopeHidden === false && s.scopeText.includes("覆盖全部") && s.scopeText.includes("5"), { scopeHidden: s.scopeHidden, scopeText: s.scopeText });
  await cdp.evaluate("(() => { const q=document.getElementById('quick-filter'); q.value=''; q.dispatchEvent(new Event('input', {bubbles:true})); })()");
  await cdp.evaluate("document.getElementById('inbox-unread').click()");
  await cdp.waitFor("document.querySelectorAll('#inbox .thread').length === 2", 3000);
  await cdp.evaluate("document.getElementById('inbox-all').click()");
  await cdp.waitFor("document.querySelectorAll('#inbox .thread').length === 5", 3000);
  await sleep(100);
  s = await state();
  check("switch_away_and_back_keeps_all_pages_without_duplicates", s.rows.length === 5 && new Set(s.rows).size === 5 && expectedAll.every(id => s.rows.includes(id)) && s.loadMoreHidden === true, { rows: s.rows, hidden: s.loadMoreHidden });

  console.log("V03_INBOX_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({name:c.name, ok:c.ok})) }));
} catch (error) {
  console.log("V03_INBOX_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
  try { rmSync(dir, { recursive: true, force: true }); } catch {}
}
