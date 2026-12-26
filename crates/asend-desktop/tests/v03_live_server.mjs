import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { spawn } from "node:child_process";
import { launchChrome, pressKey, screenshot } from "./v01_lib.mjs";

const sleep = ms => new Promise(r => setTimeout(r, ms));
const checks = [];
function check(name, condition, detail) {
  checks.push({ name, ok: !!condition, detail });
  if (!condition) throw new Error(name + (detail === undefined ? "" : ": " + (typeof detail === "string" ? detail : JSON.stringify(detail))));
}
function startServer(label) {
  const dataDir = mkdtempSync(resolve("target/v03-live-" + label + "-"));
  const child = spawn(resolve("target/debug/asend-desktop"), ["serve", "--data-dir", dataDir, "--bind", "127.0.0.1:0"], { stdio: ["ignore", "pipe", "pipe"] });
  child.stderr.on("data", () => {});
  const ready = new Promise((resolveBase, rejectBase) => {
    let out = "";
    const timer = setTimeout(() => rejectBase(new Error(label + " serve timeout")), 8000);
    child.stdout.on("data", chunk => {
      out += chunk.toString();
      const match = out.match(/asend-desktop listening addr=(http:\/\/127\.0\.0\.1:\d+)/);
      if (match) { clearTimeout(timer); resolveBase(match[1]); }
    });
    child.on("exit", code => { clearTimeout(timer); rejectBase(new Error(label + " serve exited " + code)); });
  });
  return { child, dataDir, ready };
}
function apiFor(base, token) {
  return async (method, path, body) => {
    const response = await fetch(base + path, {
      method,
      headers: { "X-Asend-Token": token, "Origin": base, "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    const data = await response.json().catch(() => null);
    if (!response.ok) throw new Error(`${method} ${path} ${response.status} ${JSON.stringify(data)}`);
    return data;
  };
}
const serverA = startServer("a");
const serverB = startServer("b");
let browser;
try {
  const [baseA, baseB] = await Promise.all([serverA.ready, serverB.ready]);
  const tokenA = (await (await fetch(baseA + "/")).text()).match(/name="asend-token" content="([^"]+)"/)?.[1];
  const tokenB = (await (await fetch(baseB + "/")).text()).match(/name="asend-token" content="([^"]+)"/)?.[1];
  if (!tokenA || !tokenB) throw new Error("session token missing");
  const apiA = apiFor(baseA, tokenA);
  const apiB = apiFor(baseB, tokenB);
  const localDomain = "11".repeat(16), localPeer = "12".repeat(16);
  const targetDomain = "21".repeat(16), targetPeer = "22".repeat(16);
  const inviteA = await apiA("POST", "/api/v1/connect/invite", { domain: localDomain, peer: localPeer });
  const inviteB = await apiB("POST", "/api/v1/connect/invite", { domain: targetDomain, peer: targetPeer });
  await apiA("POST", "/api/v1/runtime/trust", { domain: targetDomain, peer: targetPeer, endpoint: inviteB.endpoint_id });
  await apiB("POST", "/api/v1/runtime/trust", { domain: localDomain, peer: localPeer, endpoint: inviteA.endpoint_id });

  // Seed 55 additional real direct conversations on B with distinct trusted peers.
  const extraCount = 55;
  for (let index = 1; index <= extraCount; index += 1) {
    const domain = (0x30 + index).toString(16).padStart(2, "0").repeat(16);
    const peer = "33".repeat(16);
    const endpoint = index.toString(16).padStart(2, "0").repeat(32);
    await apiB("POST", "/api/v1/runtime/trust", { domain, peer, endpoint });
    await apiB("POST", "/api/v1/conversations", {
      operation_id: "v03-live-conv-" + index,
      local_domain: targetDomain, local_peer: targetPeer,
      target_domain: domain, target_peer: peer, target_endpoint: endpoint,
    });
  }
  await apiB("PUT", `/api/v1/contacts/${localDomain}/${localPeer}`, { display_name: "真实分页联系人" });

  const runtimeB = await apiB("POST", "/api/v1/runtime/start", { listen: "127.0.0.1:0", domain: targetDomain, peer: targetPeer });
  const created = await apiA("POST", "/api/v1/conversations", {
    operation_id: "v03-live-main-conversation",
    local_domain: localDomain, local_peer: localPeer,
    target_domain: targetDomain, target_peer: targetPeer, target_endpoint: inviteB.endpoint_id,
  });
  const mainId = created.conversation_id;
  for (let index = 1; index <= 3; index += 1) {
    await apiA("POST", "/api/v1/messages/send", {
      operation_id: `v03-live-message-${index}`,
      local_domain: localDomain, local_peer: localPeer, conversation_id: mainId,
      addr: runtimeB.listen_addr, target_domain: targetDomain, target_peer: targetPeer,
      target_endpoint: inviteB.endpoint_id, delivery: 2,
      text: `真实分页消息 ${index}`,
    });
  }

  // Real API pagination contract: 50 + 6 rows with paired cursor and no duplicates.
  const page1 = await apiB("GET", "/api/v1/inbox?filter=all");
  check("api_first_page_50_and_cursor", page1.conversations.length === 50 && page1.has_more === true && page1.next_cursor && typeof page1.next_cursor.before_ms === "number" && /^[0-9a-f]{32}$/.test(page1.next_cursor.before_id), { rows: page1.conversations.length, hasMore: page1.has_more, next: page1.next_cursor });
  check("api_totals_real", page1.counts.conversations === 56 && page1.counts.unread_messages === 3, page1.counts);
  const page2 = await apiB("GET", `/api/v1/inbox?filter=all&before_ms=${page1.next_cursor.before_ms}&before_id=${page1.next_cursor.before_id}`);
  check("api_second_page_6_complete", page2.conversations.length === 6 && page2.has_more === false && page2.next_cursor === null, { rows: page2.conversations.length, hasMore: page2.has_more, next: page2.next_cursor });
  const allIds = [...page1.conversations, ...page2.conversations].map(item => item.conversation_id);
  check("api_pages_cover_all_without_duplicates", allIds.length === 56 && new Set(allIds).size === 56 && allIds.includes(mainId), { count: allIds.length, unique: new Set(allIds).size, main: allIds.includes(mainId) });
  const unread = await apiB("GET", "/api/v1/inbox?filter=unread");
  check("api_unread_filter_real", unread.conversations.length === 1 && unread.conversations[0].conversation_id === mainId && unread.counts.unread_messages === 3, { rows: unread.conversations.map(item => item.conversation_id), counts: unread.counts });

  const outDir = resolve("evidence/V03-LIVE-001");
  mkdirSync(outDir, { recursive: true });
  browser = await launchChrome(baseB, 1440, 900);
  const { cdp } = browser;
  const ready = await cdp.waitFor("document.readyState === 'complete' && document.querySelectorAll('#inbox .thread').length === 50 && document.getElementById('inbox-status').textContent.includes('会话 56')", 15000);
  check("ui_loads_first_page_50", ready, await cdp.evaluate("({rows:document.querySelectorAll('#inbox .thread').length,status:document.getElementById('inbox-status').textContent})"));
  const state = async () => cdp.evaluate(`(() => {
    const btn = document.getElementById('inbox-load-more');
    const scope = document.getElementById('inbox-search-scope');
    return {
      rows: Array.from(document.querySelectorAll('#inbox .thread')).map(r => r.getAttribute('data-conversation-id')),
      loadMoreHidden: btn.hidden,
      loadMoreDisabled: btn.disabled,
      loadMoreText: btn.textContent,
      scopeHidden: scope.hidden,
      scopeText: scope.textContent,
      status: document.getElementById('inbox-status').textContent,
      unreadTab: document.getElementById('inbox-unread').textContent,
      activeFilter: ['all','unread','devices'].find(k => document.getElementById('inbox-' + k).className === 'active'),
      thread: document.getElementById('thread-name').textContent,
      draft: document.getElementById('send-text').value,
      timeline: document.getElementById('timeline').innerText,
      activeId: document.activeElement ? document.activeElement.id : null,
    };
  })()`);
  let s = await state();
  check("ui_first_page_controls_and_totals", s.rows.length === 50 && new Set(s.rows).size === 50 && s.loadMoreHidden === false && s.loadMoreText === "加载更多" && s.status === "会话 56 · 未读消息 3" && s.unreadTab === "未读 3", { rows: s.rows.length, loadMoreHidden: s.loadMoreHidden, loadMoreText: s.loadMoreText, status: s.status, unreadTab: s.unreadTab });

  // Select the real main conversation and persist a real draft through the API.
  await cdp.evaluate(`document.querySelector('#inbox .thread[data-conversation-id="${mainId}"]').click()`);
  const threadReady = await cdp.waitFor("document.getElementById('thread-name').textContent.includes('真实分页联系人') && document.getElementById('timeline').innerText.includes('真实分页消息 3')", 8000);
  check("ui_real_conversation_and_messages_visible", threadReady, await cdp.evaluate("({thread:document.getElementById('thread-name').textContent,timeline:document.getElementById('timeline').innerText})"));
  await cdp.evaluate("(() => { const ed=document.getElementById('send-text'); ed.value='真实分页草稿'; ed.dispatchEvent(new Event('input',{bubbles:true})); })()");
  let draftSaved = false;
  for (let attempt = 0; attempt < 40; attempt += 1) {
    const inbox = await apiB("GET", "/api/v1/inbox?filter=all");
    if (Array.isArray(inbox.drafts) && inbox.drafts.some(d => d.conversation_id === mainId && d.text === "真实分页草稿")) { draftSaved = true; break; }
    await sleep(100);
  }
  check("ui_real_draft_persisted_to_messages_db", draftSaved, await apiB("GET", "/api/v1/inbox?filter=all").then(data => data.drafts));

  // Search scope marks loaded-only while more pages remain.
  await cdp.evaluate("(() => { const q=document.getElementById('quick-filter'); q.value='真实'; q.dispatchEvent(new Event('input',{bubbles:true})); })()");
  await sleep(100);
  s = await state();
  check("ui_search_scope_loaded_only_50_of_56", s.scopeHidden === false && s.scopeText === "搜索范围：仅覆盖已加载的 50 / 56 个会话" && s.rows.length === 1 && s.rows[0] === mainId, { scopeHidden: s.scopeHidden, scopeText: s.scopeText, rows: s.rows });
  await cdp.evaluate("(() => { const q=document.getElementById('quick-filter'); q.value=''; q.dispatchEvent(new Event('input',{bubbles:true})); })()");
  await sleep(100);
  s = await state();
  check("ui_search_scope_hidden_without_query", s.scopeHidden === true && s.rows.length === 50, { scopeHidden: s.scopeHidden, rows: s.rows.length });
  await screenshot(cdp, resolve(outDir, "pagination-first-page-1440.png"));

  // Keyboard loads the second page; list deduplicates and preserves selection/draft.
  await cdp.evaluate("document.getElementById('inbox-load-more').focus()");
  await pressKey(cdp, "Enter", "Enter", 13);
  const allLoaded = await cdp.waitFor("document.querySelectorAll('#inbox .thread').length === 56 && document.getElementById('inbox-load-more').hidden === true", 8000);
  await sleep(150);
  s = await state();
  check("ui_keyboard_next_page_loads_56_unique", allLoaded && s.rows.length === 56 && new Set(s.rows).size === 56 && allIds.every(id => s.rows.includes(id)) && s.loadMoreHidden === true, { rows: s.rows.length, unique: new Set(s.rows).size, hidden: s.loadMoreHidden });
  check("ui_next_page_preserves_thread_and_draft", s.thread === "真实分页联系人" && s.draft === "真实分页草稿" && s.timeline.includes("真实分页消息 3"), { thread: s.thread, draft: s.draft });
  await cdp.evaluate("(() => { const q=document.getElementById('quick-filter'); q.value='真实'; q.dispatchEvent(new Event('input',{bubbles:true})); })()");
  await sleep(100);
  s = await state();
  check("ui_search_scope_reports_all_loaded_56", s.scopeHidden === false && s.scopeText === "搜索范围：覆盖全部 56 个会话", { scopeHidden: s.scopeHidden, scopeText: s.scopeText });
  await cdp.evaluate("(() => { const q=document.getElementById('quick-filter'); q.value=''; q.dispatchEvent(new Event('input',{bubbles:true})); })()");
  await sleep(100);
  await screenshot(cdp, resolve(outDir, "pagination-all-loaded-1440.png"));

  // Real unread filter returns only the conversation with incoming messages.
  await cdp.evaluate("document.getElementById('inbox-unread').click()");
  const unreadReady = await cdp.waitFor("document.querySelectorAll('#inbox .thread').length === 1 && document.getElementById('inbox-unread').className === 'active' && document.getElementById('inbox-status').textContent.includes('会话 1')", 6000);
  await sleep(120);
  s = await state();
  check("ui_unread_filter_real_rows_and_totals", unreadReady && s.rows.length === 1 && s.rows[0] === mainId && s.status === "会话 1 · 未读消息 3", { rows: s.rows, status: s.status, activeFilter: s.activeFilter });
  check("ui_unread_filter_preserves_thread_and_draft", s.thread === "真实分页联系人" && s.draft === "真实分页草稿", { thread: s.thread, draft: s.draft });
  await screenshot(cdp, resolve(outDir, "pagination-unread-filter-1440.png"));

  // Switching back to all reuses its loaded pages without duplicates.
  await cdp.evaluate("document.getElementById('inbox-all').click()");
  const backReady = await cdp.waitFor("document.querySelectorAll('#inbox .thread').length === 56 && document.getElementById('inbox-all').className === 'active'", 5000);
  await sleep(120);
  s = await state();
  check("ui_back_to_all_keeps_56_unique_and_selection", backReady && s.rows.length === 56 && new Set(s.rows).size === 56 && s.loadMoreHidden === true && s.thread === "真实分页联系人" && s.draft === "真实分页草稿", { rows: s.rows.length, unique: new Set(s.rows).size, hidden: s.loadMoreHidden, thread: s.thread, draft: s.draft });

  console.log("V03_LIVE_SERVER_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })), baseB }));
} catch (error) {
  console.log("V03_LIVE_SERVER_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
  for (const server of [serverA, serverB]) {
    try { server.child.kill("SIGINT"); } catch {}
  }
  await sleep(200);
  for (const server of [serverA, serverB]) {
    try { server.child.kill("SIGKILL"); } catch {}
    try { rmSync(server.dataDir, { recursive: true, force: true }); } catch {}
  }
}
