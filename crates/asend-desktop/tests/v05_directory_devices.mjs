import { mkdirSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { buildV05Page } from "./v05_lib.mjs";
import { launchChrome, pressKey } from "./v01_lib.mjs";

const checks = [];
function check(name, condition, detail) {
  checks.push({ name, ok: !!condition, detail });
  if (!condition) throw new Error(name + (detail === undefined ? "" : ": " + (typeof detail === "string" ? detail : JSON.stringify(detail))));
}
const sleep = ms => new Promise(r => setTimeout(r, ms));

const { path, dir } = buildV05Page();
let browser;
try {
  browser = await launchChrome(path, 1440, 900);
  const { cdp } = browser;
  await cdp.waitFor("document.querySelectorAll('#inbox .thread').length >= 4", 8000);
  const v05 = await cdp.evaluate("window.__v05");
  const devices = v05.devices;
  const openQuick = async () => {
    await cdp.evaluate("document.getElementById('nav-devices').click()");
    await cdp.waitFor("document.getElementById('page-devices').hidden === false", 3000);
    await cdp.evaluate("document.getElementById('devices-quick-send').click()");
    await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '快速投送'", 3000);
  };
  const fillQuickConnection = async () => {
    await cdp.evaluate(`(() => {
      document.getElementById('quick-send-local-domain').value = ${JSON.stringify(devices.a.domain_id)};
      document.getElementById('quick-send-local-peer').value = ${JSON.stringify(devices.a.peer_id)};
      document.getElementById('quick-send-addr').value = '127.0.0.1:49311';
      ['quick-send-local-domain','quick-send-local-peer','quick-send-addr'].forEach(id => document.getElementById(id).dispatchEvent(new Event('input', {bubbles:true})));
    })()`);
  };

  // 1) Directory: centered 860px list, six colored categories, common contacts, dialogs.
  await cdp.evaluate("document.getElementById('nav-directory').click()");
  await cdp.waitFor("document.getElementById('page-directory').hidden === false && !!document.getElementById('directory')", 4000);
  await sleep(180);
  const directory = await cdp.evaluate(`(() => {
    const page = document.getElementById('page-directory');
    const inner = page.querySelector('.directory-inner');
    const cs = inner ? getComputedStyle(inner) : null;
    const ids = ['dir-devices','dir-people','dir-groups','dir-bots','dir-apps','dir-nearby'];
    const cats = ids.map(id => {
      const node = document.getElementById(id);
      const tile = node ? node.querySelector('.dir-tile') : null;
      const tcs = tile ? getComputedStyle(tile) : null;
      return node ? { id, text: node.innerText, title: (node.querySelector('.dir-category-title') || {}).textContent || '', desc: ((node.querySelector('.dir-category-desc') || {}).textContent || ''), svg: !!node.querySelector('svg'), chevron: !!node.querySelector('.dir-chevron'), bg: tcs ? tcs.backgroundColor : '', radius: tcs ? tcs.borderRadius : '' } : null;
    });
    const contacts = Array.from(page.querySelectorAll('#dir-common .dir-contact-row')).map(row => ({ text: row.innerText, name: (row.querySelector('strong') || {}).textContent || '', avatar: !!row.querySelector('.object-avatar') }));
    return {
      pageHidden: page.hidden,
      inner: inner ? { maxWidth: cs.maxWidth, padding: cs.padding, width: inner.getBoundingClientRect().width } : null,
      cats,
      contacts,
      commonText: (page.querySelector('#dir-common') || {}).innerText || '',
      status: (document.getElementById('directory-status') || {}).textContent || '',
    };
  })()`);
  check("directory_centered_860_padding_24", directory.pageHidden === false && directory.inner && directory.inner.maxWidth === "860px" && directory.inner.padding === "24px" && directory.inner.width <= 860, directory.inner);
  const categoryIds = ["我的设备", "联系人", "群组", "智能助手", "应用与服务", "附近设备"];
  check("directory_has_six_colored_icon_categories", directory.cats.length === 6 && directory.cats.every((c, i) => c && c.title === categoryIds[i] && c.svg && c.chevron && c.desc.length > 0) && new Set(directory.cats.map(c => c.bg)).size >= 4, directory.cats);
  check("directory_contacts_are_known_not_full_directory", directory.cats[1].desc.includes("完整联系人目录未接入") && directory.cats[1].desc.includes("已有备注") === false || directory.cats[1].desc.includes("已有备注") || directory.cats[1].text.includes("完整联系人目录未接入"), directory.cats[1]);
  check("directory_common_contacts_use_real_conversation_objects", directory.contacts.length === 2 && directory.contacts.every(c => c.avatar) && directory.contacts.some(c => c.name === "林知夏") && directory.contacts.some(c => c.name === "周予安") && directory.commonText.includes("常用联系人"), directory.contacts);
  // Directory load failure + retry.
  await cdp.evaluate("window.__directoryFail = true; document.getElementById('nav-directory').click();");
  await cdp.waitFor("document.getElementById('directory-status').textContent.includes('通讯录读取失败')", 3000);
  const dirFail = await cdp.evaluate("({status:document.getElementById('directory-status').textContent, retry:!!document.getElementById('directory-retry')})");
  check("directory_load_failure_shows_retry", dirFail.status.includes("通讯录读取失败") && dirFail.retry, dirFail);
  await cdp.evaluate("window.__directoryFail = false; document.getElementById('directory-retry').click();");
  await cdp.waitFor("!document.getElementById('directory-status').textContent.includes('通讯录读取失败')", 3000);
  const dirRecovered = await cdp.evaluate("({status:document.getElementById('directory-status').textContent, cats:document.querySelectorAll('#directory .dir-category').length, rows:document.querySelectorAll('#device-picker .device-row').length})");
  check("directory_retry_recovers_categories_and_devices", dirRecovered.cats === 6 && !dirRecovered.status.includes("读取失败"), dirRecovered);
  // Category dialogs: known items + honest gaps.
  await cdp.evaluate("document.getElementById('dir-people').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '联系人'", 3000);
  const peopleDialog = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, entries:Array.from(document.querySelectorAll('dialog[open] .entry')).map(e => e.innerText)})");
  check("contacts_category_lists_known_contacts_and_gap", peopleDialog.text.includes("完整联系人目录未接入") && peopleDialog.text.includes("已有备注") && peopleDialog.entries.some(e => e.includes("林知夏")) && peopleDialog.entries.some(e => e.includes("周予安")), peopleDialog);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await cdp.evaluate("document.getElementById('dir-groups').click()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '群组'", 3000);
  const groupsDialog = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, entries:Array.from(document.querySelectorAll('dialog[open] .entry')).map(e => e.innerText)})");
  check("groups_category_lists_known_groups_and_gap", groupsDialog.text.includes("群组目录未接入") && groupsDialog.entries.some(e => e.includes("山野计划 · 创作组")), groupsDialog);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await cdp.evaluate("document.getElementById('dir-apps').click()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '应用与服务'", 3000);
  const appsDialog = await cdp.evaluate("document.querySelector('dialog[open]').innerText");
  check("apps_category_does_not_fabricate_services", appsDialog.includes("未接入") && !appsDialog.includes("活动日历"), appsDialog);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await cdp.evaluate("document.getElementById('dir-bots').click()");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '智能助手'", 3000);
  const botsDialog = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, entries:Array.from(document.querySelectorAll('dialog[open] .entry')).map(e => e.innerText)})");
  check("assistants_category_shows_real_assistant_only", botsDialog.text.includes("目录未接入") && botsDialog.entries.some(e => e.includes("小岚助手")), botsDialog);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  // Common contact opens real conversation.
  await cdp.evaluate("Array.from(document.querySelectorAll('#dir-common .dir-contact-row')).find(r => r.innerText.includes('林知夏')).click()");
  await cdp.waitFor("document.getElementById('page-messages').hidden === false && document.getElementById('thread-name').textContent === '林知夏'", 4000);
  check("directory_contact_opens_real_conversation", (await cdp.evaluate("document.getElementById('thread-name').textContent")) === "林知夏");

  // 2) Directory nearby discovery: fresh/expired/verify/retry/no auto trust.
  await cdp.evaluate("document.getElementById('nav-directory').click()");
  await cdp.waitFor("document.getElementById('page-directory').hidden === false", 3000);
  const trustBeforeNearby = await cdp.evaluate("window.__calls.filter(c => c.url.includes('/runtime/trust')).length");
  await cdp.evaluate("document.getElementById('dir-nearby').click()");
  await cdp.waitFor("document.getElementById('nearby-list').hidden === false && document.getElementById('nearby-status').textContent.includes('发现 2 台附近设备')", 4000);
  const nearby = await cdp.evaluate(`(() => {
    const panel = document.getElementById('nearby-panel');
    const items = Array.from(document.querySelectorAll('#nearby-list .nearby-item')).map(item => ({
      address: item.getAttribute('data-address'),
      text: item.innerText,
      expired: item.classList.contains('expired') || item.getAttribute('data-expired') === 'true',
      fillDisabled: !!(item.querySelector('.nearby-fill') || {disabled:true}).disabled,
      verifyDisabled: !!(item.querySelector('.nearby-verify') || {disabled:true}).disabled,
      fill: !!item.querySelector('.nearby-fill'),
      verify: !!item.querySelector('.nearby-verify'),
    }));
    return {
      panelHidden: panel ? panel.hidden : null,
      status: document.getElementById('nearby-status').textContent,
      scanText: document.getElementById('nearby-scan').textContent,
      items,
      trustCalls: window.__calls.filter(c => c.url.includes('/runtime/trust')).length,
    };
  })()`);
  const freshNearby = nearby.items.find(i => i.address === "192.168.124.18:49210");
  const expiredNearby = nearby.items.find(i => i.address === "192.168.124.19:49210");
  check("nearby_discovery_marks_unverified_and_expired_without_auto_trust", nearby.panelHidden === false && nearby.items.length === 2 && freshNearby && freshNearby.text.includes("未验证") && !freshNearby.expired && freshNearby.fill && freshNearby.verify && !freshNearby.fillDisabled && !freshNearby.verifyDisabled && expiredNearby && expiredNearby.expired && expiredNearby.text.includes("已过期") && expiredNearby.fillDisabled && expiredNearby.verifyDisabled && nearby.trustCalls === trustBeforeNearby && nearby.scanText.includes("重新扫描"), nearby);
  // fill file send address retains real behavior, no trust.
  await cdp.evaluate(`document.querySelector('#nearby-list .nearby-item[data-address="192.168.124.18:49210"] .nearby-fill').click()`);
  const nearbyFill = await cdp.evaluate("({addr:document.getElementById('file-send-addr').value, data:document.getElementById('file-send-data-addr').value, trust:window.__calls.filter(c => c.url.includes('/runtime/trust')).length})");
  check("nearby_fill_address_does_not_auto_trust", nearbyFill.addr === "192.168.124.18:49210" && nearbyFill.data === "192.168.124.18:49211" && nearbyFill.trust === trustBeforeNearby, nearbyFill);
  // verify opens manual pairing with mutual verification flow, no auto trust.
  await cdp.evaluate(`document.querySelector('#nearby-list .nearby-item[data-address="192.168.124.18:49210"] .nearby-verify').click()`);
  await cdp.waitFor("document.getElementById('page-devices').hidden === false && document.getElementById('device-connect').hidden === false && document.activeElement && document.activeElement.id === 'connect-code'", 4000);
  const nearbyVerify = await cdp.evaluate("({view:document.getElementById('app').getAttribute('data-view'), connectHidden:document.getElementById('device-connect').hidden, active:document.activeElement && document.activeElement.id, confirm:document.getElementById('connect-confirm').textContent, preview:document.getElementById('connect-preview').textContent, trust:window.__calls.filter(c => c.url.includes('/runtime/trust')).length})");
  check("nearby_verify_opens_existing_mutual_pairing_without_trust", nearbyVerify.view === "devices" && nearbyVerify.connectHidden === false && nearbyVerify.active === "connect-code" && nearbyVerify.confirm.includes("核对码一致") && nearbyVerify.trust === trustBeforeNearby, nearbyVerify);
  // Nearby failure + retry.
  await cdp.evaluate("document.getElementById('nav-directory').click(); document.getElementById('dir-nearby').click();");
  await cdp.waitFor("document.getElementById('nearby-status').textContent.includes('发现 2 台附近设备')", 4000);
  await cdp.evaluate("window.__failNearby = true; document.getElementById('nearby-scan').click();");
  await cdp.waitFor("document.getElementById('nearby-status').textContent.includes('扫描失败')", 3000);
  const nearFail = await cdp.evaluate("({status:document.getElementById('nearby-status').textContent, scan:document.getElementById('nearby-scan').textContent, items:document.querySelectorAll('#nearby-list .nearby-item').length})");
  check("nearby_scan_failure_honest_and_retry_available", nearFail.status.includes("扫描失败") && !nearFail.status.includes("发现") && nearFail.items === 0 && (nearFail.scan.includes("重试") || nearFail.scan.includes("重新扫描")), nearFail);
  await cdp.evaluate("window.__failNearby = false; document.getElementById('nearby-scan').click();");
  await cdp.waitFor("document.getElementById('nearby-status').textContent.includes('发现 2 台附近设备')", 4000);
  check("nearby_retry_recovers_discovery", (await cdp.evaluate("document.querySelectorAll('#nearby-list .nearby-item').length")) === 2);

  // 3) Three My Devices entries enter one workspace and record source.
  const sources = {};
  await cdp.evaluate("document.getElementById('nav-directory').click(); document.getElementById('dir-devices').click();");
  await cdp.waitFor("document.getElementById('page-devices').hidden === false", 3000);
  sources.directory = await cdp.evaluate("({source:document.getElementById('app').getAttribute('data-devices-source'), view:document.getElementById('app').getAttribute('data-view'), hasQuick:!!document.getElementById('devices-quick-send')})");
  await cdp.evaluate("document.getElementById('nav-messages').click(); document.getElementById('open-devices').click();");
  await cdp.waitFor("document.getElementById('page-devices').hidden === false", 3000);
  sources.list = await cdp.evaluate("({source:document.getElementById('app').getAttribute('data-devices-source'), view:document.getElementById('app').getAttribute('data-view'), hasQuick:!!document.getElementById('devices-quick-send')})");
  await cdp.evaluate("document.getElementById('nav-devices').click();");
  await cdp.waitFor("document.getElementById('page-devices').hidden === false", 3000);
  sources.nav = await cdp.evaluate("({source:document.getElementById('app').getAttribute('data-devices-source'), view:document.getElementById('app').getAttribute('data-view'), hasQuick:!!document.getElementById('devices-quick-send')})");
  check("three_my_devices_entries_share_workspace_and_record_source", sources.directory.source === "directory" && sources.list.source === "list" && sources.nav.source === "nav" && [sources.directory, sources.list, sources.nav].every(s => s.view === "devices" && s.hasQuick), sources);

  // 4) Devices workspace layout, main card, tabs, verified list states.
  await sleep(150);
  const deviceLayout = await cdp.evaluate(`(() => {
    const page = document.getElementById('page-devices');
    const inner = page.querySelector('.devices-inner');
    const cs = inner ? getComputedStyle(inner) : null;
    const launch = page.querySelector('.device-launch');
    const tabs = ['tab-devices','tab-records','tab-files','tab-sync'].map(id => { const b=document.getElementById(id); return b ? b.textContent.trim() : null; });
    const rows = Array.from(document.querySelectorAll('#device-picker .device-row')).map(r => ({
      endpoint: r.getAttribute('data-endpoint-id'),
      text: r.innerText,
      sendDisabled: !!(r.querySelector('.device-row-send') || {disabled:true}).disabled,
      sendText: (r.querySelector('.device-row-send') || {}).textContent || '',
    }));
    return {
      inner: inner ? { maxWidth: cs.maxWidth, padding: cs.padding, width: inner.getBoundingClientRect().width } : null,
      launchText: launch ? launch.innerText : '',
      hasArt: !!(launch && launch.querySelector('.device-launch-art svg')),
      quickText: (document.getElementById('devices-quick-send') || {}).textContent || '',
      addText: (document.getElementById('devices-add-device') || {}).textContent || '',
      tabs,
      panelDevices: document.getElementById('device-tab-devices') ? !document.getElementById('device-tab-devices').hidden : null,
      panelRecordsHidden: document.getElementById('device-tab-records') ? document.getElementById('device-tab-records').hidden : null,
      panelFilesHidden: document.getElementById('device-tab-files') ? document.getElementById('device-tab-files').hidden : null,
      panelSyncHidden: document.getElementById('device-tab-sync') ? document.getElementById('device-tab-sync').hidden : null,
      advancedHidden: document.getElementById('devices-advanced') ? document.getElementById('devices-advanced').hidden : null,
      runtimeHidden: document.getElementById('device-runtime') ? document.getElementById('device-runtime').hidden : null,
      verifiedCount: (document.getElementById('devices-verified-count') || {}).textContent || '',
      rows,
      recent: (document.getElementById('devices-recent-relay') || {}).innerText || '',
    };
  })()`);
  check("devices_centered_960_main_card_and_add_device", deviceLayout.inner && deviceLayout.inner.maxWidth === "960px" && deviceLayout.inner.padding === "24px" && deviceLayout.inner.width <= 960 && deviceLayout.hasArt && deviceLayout.launchText.includes("设备接力") && deviceLayout.launchText.includes("随手投送文字、链接和命令") && deviceLayout.quickText.includes("快速投送") && deviceLayout.addText.includes("添加设备"), deviceLayout);
  check("devices_main_tabs_are_exactly_four_prototype_tabs", JSON.stringify(deviceLayout.tabs) === JSON.stringify(["设备列表","接力记录","文件传输","同步设置"]) && deviceLayout.panelDevices === true && deviceLayout.panelRecordsHidden === true && deviceLayout.panelFilesHidden === true && deviceLayout.panelSyncHidden === true && deviceLayout.advancedHidden === true, deviceLayout.tabs);
  check("devices_verified_list_distinguishes_active_and_expired_without_online_claim", deviceLayout.rows.length === 3 && deviceLayout.rows.every(r => r.text.includes("在线状态未知") ? !r.text.includes("在线 ·") : true) && deviceLayout.rows.filter(r => r.endpoint === devices.a.endpoint_id || r.endpoint === devices.b.endpoint_id).every(r => r.text.includes("已验证") && r.text.includes("在线状态未知") && !r.sendDisabled && r.sendText.includes("投送")) && deviceLayout.rows.filter(r => r.endpoint === devices.expired.endpoint_id).every(r => r.text.includes("绑定已过期") && r.sendDisabled) && deviceLayout.verifiedCount.includes("2"), deviceLayout.rows);
  check("devices_recent_relay_uses_real_record", deviceLayout.recent.includes("git status --short") && deviceLayout.recent.includes("待复制"), deviceLayout.recent);

  // 5) Add device opens existing add-device dialog; no trust/write.
  const callsBeforeAdd = await cdp.evaluate("window.__calls.length");
  await cdp.evaluate("document.getElementById('devices-add-device').click()");
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent === '添加设备'", 3000);
  const addDialog = await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).map(e => e.innerText)");
  check("devices_add_device_opens_existing_choices_without_write", addDialog.length === 2 && addDialog.some(t => t.includes("查找附近设备")) && addDialog.some(t => t.includes("手动连接与配对")) && (await cdp.evaluate("window.__calls.length")) === callsBeforeAdd, addDialog);
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(80);

  // 6) Tabs: records, files, sync, advanced settings.
  await cdp.evaluate("document.getElementById('tab-records').click()");
  await sleep(120);
  const recordsTab = await cdp.evaluate(`(() => ({hidden:document.getElementById('device-tab-records').hidden, rows:Array.from(document.querySelectorAll('#devices-records .relay-record-row')).map(r => ({id:r.getAttribute('data-message-id'), text:r.innerText})), status:(document.getElementById('devices-records-status')||{}).textContent||''}))()`);
  check("devices_records_tab_lists_real_relay_records", recordsTab.hidden === false && recordsTab.rows.some(r => r.id === v05.relayId && r.text.includes("git status --short") && r.text.includes("待复制")), recordsTab);
  await cdp.evaluate("document.getElementById('tab-files').click()");
  await cdp.waitFor("document.getElementById('device-tab-files').hidden === false", 3000);
  const filesTab = await cdp.evaluate(`(() => ({rows:Array.from(document.querySelectorAll('#devices-files .device-file-row')).map(r => ({id:r.getAttribute('data-transfer-id'), text:r.innerText})), open:!!document.getElementById('devices-open-files'), text:document.getElementById('devices-files').innerText}))()`);
  check("devices_files_tab_lists_real_file_tasks", filesTab.rows.length === 1 && filesTab.rows[0].id === v05.transfer && filesTab.rows[0].text.includes("文件名待获取") && filesTab.rows[0].text.includes("已就绪") && filesTab.open, filesTab);
  await cdp.evaluate("document.querySelector('#devices-files .device-file-row').click()");
  await cdp.waitFor("document.getElementById('page-files').hidden === false", 3000);
  const deviceFileOpen = await cdp.evaluate(`(() => { const card=document.querySelector('#files .file-task[data-transfer-id="${v05.transfer}"]'); return {page:document.getElementById('page-files').hidden===false, found:!!card, selected:!!(card&&card.classList.contains('selected')), focused:!!(card&&document.activeElement===card)}; })()`);
  check("devices_file_row_opens_corresponding_task", deviceFileOpen.page && deviceFileOpen.found && deviceFileOpen.selected && deviceFileOpen.focused, deviceFileOpen);
  await cdp.evaluate("document.getElementById('nav-devices').click(); document.getElementById('tab-sync').click();");
  await cdp.waitFor("document.getElementById('device-tab-sync').hidden === false && document.getElementById('relay-settings-status').textContent.includes('修订')", 3000);
  await cdp.evaluate("(() => { const m=document.getElementById('relay-mode'); m.value='quick'; m.dispatchEvent(new Event('change',{bubbles:true})); document.getElementById('relay-settings-save').click(); })()");
  await cdp.waitFor("document.getElementById('relay-settings-status').textContent.includes('已保存修订 1')", 4000);
  const syncTab = await cdp.evaluate("({mode:document.getElementById('relay-mode').value, status:document.getElementById('relay-settings-status').textContent, puts:window.__calls.filter(c => c.method === 'POST' && c.url === '/api/v1/relay/settings').map(c => JSON.parse(c.body))})");
  check("devices_sync_tab_saves_real_relay_settings", syncTab.mode === "quick" && syncTab.status.includes("已保存修订 1") && syncTab.puts.length === 1 && syncTab.puts[0].mode === "quick" && syncTab.puts[0].base_revision === 0, syncTab);
  await cdp.evaluate("document.getElementById('tab-devices').click(); document.getElementById('devices-advanced-toggle').click();");
  await cdp.waitFor("document.getElementById('devices-advanced').hidden === false", 3000);
  const advanced = await cdp.evaluate(`(() => ({hidden:document.getElementById('devices-advanced').hidden, sub:['adv-tab-runtime','adv-tab-connect','adv-tab-flows'].map(id => { const b=document.getElementById(id); return b ? b.textContent.trim() : null; }), runtimeHidden:document.getElementById('device-runtime').hidden, hasRuntimeListen:!!document.getElementById('runtime-listen'), hasConnectCode:!!document.getElementById('connect-code'), hasFlows:!!document.getElementById('flows'), activePanel: ['device-runtime','device-connect','device-flows'].filter(id => !document.getElementById(id).hidden)}))()`);
  check("advanced_settings_hold_runtime_address_connect_and_diagnostics", advanced.hidden === false && JSON.stringify(advanced.sub) === JSON.stringify(["运行时","连接与配对","诊断"]) && advanced.runtimeHidden === false && advanced.hasRuntimeListen && advanced.hasConnectCode && advanced.hasFlows && JSON.stringify(advanced.activePanel) === JSON.stringify(["device-runtime"]), advanced);
  await cdp.evaluate("document.getElementById('adv-tab-connect').click();");
  await sleep(100);
  const advConnect = await cdp.evaluate("({runtime:document.getElementById('device-runtime').hidden, connect:document.getElementById('device-connect').hidden, flows:document.getElementById('device-flows').hidden})");
  check("advanced_connect_tab_shows_mutual_pairing", advConnect.runtime === true && advConnect.connect === false && advConnect.flows === true, advConnect);
  await cdp.evaluate("document.getElementById('devices-advanced-close').click();");
  await sleep(100);
  check("advanced_settings_can_close", (await cdp.evaluate("document.getElementById('devices-advanced').hidden")) === true);

  // 7) Quick send: no binding -> no target, no send.
  await cdp.evaluate("window.__devices = [];");
  await openQuick();
  await cdp.waitFor("!!document.getElementById('quick-send-text')", 3000);
  const quickInitial = await cdp.evaluate("({step:document.querySelector('.quick-send-dialog-state') ? document.querySelector('.quick-send-dialog-state').getAttribute('data-step') : '', title:document.getElementById('app-dialog-title').textContent})");
  check("quick_send_opens_on_edit_step", quickInitial.step === "edit" && quickInitial.title === "快速投送", quickInitial);
  await cdp.evaluate("(() => { const t=document.getElementById('quick-send-text'); t.value='无绑定草稿'; t.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('quick-send-next-target').click(); })()");
  await cdp.waitFor("!!document.getElementById('quick-send-targets')", 3000);
  const noBinding = await cdp.evaluate("({targets:Array.from(document.querySelectorAll('#quick-send-targets .quick-target-row')).length, text:document.getElementById('quick-send-targets').innerText, nextDisabled:document.getElementById('quick-send-next-preview').disabled, sends:window.__relaySendBodies.length, empty:!!document.querySelector('#quick-send-targets .empty')})");
  check("quick_send_no_binding_shows_empty_and_blocks_preview", noBinding.targets === 0 && noBinding.text.includes("暂无有效绑定") && noBinding.nextDisabled === true && noBinding.sends === 0, noBinding);
  // Cancel preserves input.
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(80);
  await cdp.evaluate("window.__devices = window.__devicesOriginal || [window.__v05.devices.a, window.__v05.devices.b, window.__v05.devices.expired];");
  await openQuick();
  await cdp.waitFor("!!document.getElementById('quick-send-text')", 3000);
  const draftAfterCancel = await cdp.evaluate("document.getElementById('quick-send-text').value");
  check("quick_send_cancel_preserves_input", draftAfterCancel === "无绑定草稿", draftAfterCancel);
  await cdp.evaluate("document.getElementById('quick-send-clear').click()");
  check("quick_send_explicit_clear_resets_draft", (await cdp.evaluate("document.getElementById('quick-send-text').value")) === "");

  // 8) Multi-binding selection + connection params + preview/confirm + revoke before confirm.
  await cdp.evaluate("(() => { const t=document.getElementById('quick-send-text'); t.value='保留输入'; t.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('quick-send-next-target').click(); })()");
  await cdp.waitFor("!!document.querySelector('#quick-send-targets .quick-target-row')", 3000);
  const multiTargets = await cdp.evaluate("Array.from(document.querySelectorAll('#quick-send-targets .quick-target-row')).map(r => ({endpoint:r.getAttribute('data-endpoint-id'), text:r.innerText, disabled:r.disabled}))");
  check("quick_send_multi_binding_lists_selectable_and_expired_targets", multiTargets.length === 3 && multiTargets.find(r => r.endpoint === devices.a.endpoint_id && !r.disabled) && multiTargets.find(r => r.endpoint === devices.b.endpoint_id && !r.disabled) && multiTargets.find(r => r.endpoint === devices.expired.endpoint_id && r.disabled && r.text.includes("绑定已过期")), multiTargets);
  await cdp.evaluate(`document.querySelector('#quick-send-targets .quick-target-row[data-endpoint-id="${devices.b.endpoint_id}"]').click()`);
  await fillQuickConnection();
  const targetSelected = await cdp.evaluate("({selected:document.querySelector('#quick-send-targets .quick-target-row.selected') ? document.querySelector('#quick-send-targets .quick-target-row.selected').getAttribute('data-endpoint-id') : '', nextDisabled:document.getElementById('quick-send-next-preview').disabled})");
  check("quick_send_target_selection_enables_preview", targetSelected.selected === devices.b.endpoint_id && targetSelected.nextDisabled === false, targetSelected);
  await cdp.evaluate("document.getElementById('quick-send-next-preview').click()");
  await cdp.waitFor("!!document.getElementById('quick-send-preview')", 3000);
  const preview = await cdp.evaluate("({text:document.getElementById('quick-send-preview').innerText, kind:document.getElementById('quick-send-kind').innerText, sends:window.__relaySendBodies.length})");
  check("quick_send_preview_shows_text_kind_and_target_without_sending", preview.text.includes("保留输入") && preview.kind.includes("文本") && preview.text.includes(devices.b.endpoint_id.slice(0, 8)) && preview.sends === 0, preview);
  await cdp.evaluate("document.getElementById('quick-send-next-confirm').click()");
  await cdp.waitFor("!!document.getElementById('quick-send-confirm')", 3000);
  const confirmStep = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, sends:window.__relaySendBodies.length})");
  check("quick_send_confirm_step_requires_explicit_confirmation", confirmStep.text.includes("确认发送") && confirmStep.text.includes("保留输入") && confirmStep.sends === 0, confirmStep);
  // Revoked/expired before confirm: remove target binding from directory.
  await cdp.evaluate("window.__devices = window.__devices.filter(d => d.endpoint_id !== " + JSON.stringify(devices.b.endpoint_id) + ");");
  await cdp.evaluate("document.getElementById('quick-send-confirm').click()");
  await cdp.waitFor("document.getElementById('quick-send-error').textContent.includes('目标已失效') || document.getElementById('quick-send-error').textContent.includes('已撤销')", 4000);
  const revokedConfirm = await cdp.evaluate("({error:document.getElementById('quick-send-error').textContent, sends:window.__relaySendBodies.length})");
  check("quick_send_blocks_target_revoked_before_confirm", revokedConfirm.error.includes("目标已失效") && revokedConfirm.sends === 0, revokedConfirm);
  await cdp.evaluate("document.getElementById('quick-send-back-edit').click()");
  await cdp.waitFor("!!document.getElementById('quick-send-text')", 3000);
  check("quick_send_failed_confirm_preserves_input", (await cdp.evaluate("document.getElementById('quick-send-text').value")) === "保留输入");
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(80);

  // 9) Unique binding success + relay send payload + result + draft clear.
  await cdp.evaluate("window.__devices = [window.__v05.devices.a];");
  await openQuick();
  await cdp.waitFor("!!document.getElementById('quick-send-text')", 3000);
  check("quick_send_draft_survives_cancel_and_failed_confirm", (await cdp.evaluate("document.getElementById('quick-send-text').value")) === "保留输入");
  await cdp.evaluate("document.getElementById('quick-send-next-target').click()");
  await cdp.waitFor("!!document.querySelector('#quick-send-targets .quick-target-row')", 3000);
  const uniqueTarget = await cdp.evaluate("({rows:document.querySelectorAll('#quick-send-targets .quick-target-row').length, selected:(document.querySelector('#quick-send-targets .quick-target-row.selected')||{getAttribute:()=>''}).getAttribute('data-endpoint-id')})");
  check("quick_send_unique_binding_auto_selects_target", uniqueTarget.rows === 1 && uniqueTarget.selected === devices.a.endpoint_id, uniqueTarget);
  await fillQuickConnection();
  await cdp.evaluate("document.getElementById('quick-send-next-preview').click()");
  await cdp.waitFor("!!document.getElementById('quick-send-preview')", 3000);
  await cdp.evaluate("document.getElementById('quick-send-next-confirm').click()");
  await cdp.waitFor("!!document.getElementById('quick-send-confirm')", 3000);
  await cdp.evaluate("document.getElementById('quick-send-confirm').click()");
  await cdp.waitFor("document.querySelector('dialog[open]') && document.getElementById('quick-send-done')", 5000);
  const sent = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, bodies:window.__relaySendBodies.slice(), step: document.querySelector('.quick-send-dialog-state') ? document.querySelector('.quick-send-dialog-state').getAttribute('data-step') : ''})");
  const lastBody = sent.bodies[sent.bodies.length - 1];
  check("quick_send_success_uses_real_relay_send_payload", sent.bodies.length === 1 && lastBody.local_domain === devices.a.domain_id && lastBody.local_peer === devices.a.peer_id && lastBody.target_domain === devices.a.domain_id && lastBody.target_peer === devices.a.peer_id && lastBody.target_endpoint === devices.a.endpoint_id && lastBody.addr === "127.0.0.1:49311" && lastBody.relay_kind === "text" && lastBody.text === "保留输入" && lastBody.delivery >= 1 && lastBody.delivery <= 3 && typeof lastBody.operation_id === "string", lastBody);
  check("quick_send_result_step_reports_delivery_and_peer_must_verify", sent.step === "result" && sent.text.includes("已投送") && sent.text.includes("对端仍需"), sent);
  await cdp.evaluate("document.getElementById('quick-send-done').click()");
  await sleep(120);
  await cdp.evaluate("document.getElementById('tab-records').click()");
  await sleep(120);
  const afterSendRecords = await cdp.evaluate("Array.from(document.querySelectorAll('#devices-records .relay-record-row')).map(r => ({id:r.getAttribute('data-message-id'), text:r.innerText}))");
  check("quick_send_updates_real_relay_records", afterSendRecords.some(r => r.text.includes("保留输入") && (r.text.includes("已投送") || r.text.includes("已送达"))), afterSendRecords);
  await openQuick();
  await cdp.waitFor("!!document.getElementById('quick-send-text')", 3000);
  check("quick_send_success_clears_persisted_draft", (await cdp.evaluate("document.getElementById('quick-send-text').value")) === "");
  await cdp.evaluate("document.getElementById('app-dialog-close').click()");
  await sleep(80);

  // 10) Send failure preserves input and allows retry.
  await cdp.evaluate("window.__devices = [window.__v05.devices.a]; window.__failRelaySend = true;");
  await openQuick();
  await cdp.waitFor("!!document.getElementById('quick-send-text')", 3000);
  await cdp.evaluate("(() => { const t=document.getElementById('quick-send-text'); t.value='失败保留'; t.dispatchEvent(new Event('input',{bubbles:true})); document.getElementById('quick-send-next-target').click(); })()");
  await cdp.waitFor("!!document.querySelector('#quick-send-targets .quick-target-row')", 3000);
  await cdp.evaluate("document.querySelector('#quick-send-targets .quick-target-row').click()");
  await fillQuickConnection();
  await cdp.evaluate("document.getElementById('quick-send-next-preview').click();");
  await cdp.waitFor("!!document.getElementById('quick-send-preview')", 3000);
  await cdp.evaluate("document.getElementById('quick-send-next-confirm').click();");
  await cdp.waitFor("!!document.getElementById('quick-send-confirm')", 3000);
  await cdp.evaluate("document.getElementById('quick-send-confirm').click();");
  await cdp.waitFor("document.getElementById('quick-send-error') && document.getElementById('quick-send-error').textContent.includes('发送失败')", 4000);
  const failSend = await cdp.evaluate("({error:document.getElementById('quick-send-error').textContent, bodies:window.__relaySendBodies.length})");
  check("quick_send_failure_preserves_input_and_reports_error", failSend.error.includes("发送失败") && failSend.bodies === 2, failSend);
  await cdp.evaluate("document.getElementById('quick-send-back-edit').click();");
  await cdp.waitFor("!!document.getElementById('quick-send-text')", 3000);
  check("quick_send_failure_returns_to_edit_with_text", (await cdp.evaluate("document.getElementById('quick-send-text').value")) === "失败保留");
  await cdp.evaluate("window.__failRelaySend = false;");
  await cdp.evaluate("document.getElementById('quick-send-next-target').click();");
  await cdp.waitFor("!!document.querySelector('#quick-send-targets .quick-target-row')", 3000);
  await cdp.evaluate("document.querySelector('#quick-send-targets .quick-target-row').click();");
  await fillQuickConnection();
  await cdp.evaluate("document.getElementById('quick-send-next-preview').click();");
  await cdp.waitFor("!!document.getElementById('quick-send-preview')", 3000);
  await cdp.evaluate("document.getElementById('quick-send-next-confirm').click();");
  await cdp.waitFor("!!document.getElementById('quick-send-confirm')", 3000);
  await cdp.evaluate("document.getElementById('quick-send-confirm').click();");
  await cdp.waitFor("!!document.getElementById('quick-send-done')", 5000);
  check("quick_send_retry_after_failure_succeeds", (await cdp.evaluate("window.__relaySendBodies.length")) === 3);
  await cdp.evaluate("document.getElementById('quick-send-done').click();");
  await sleep(100);

  // 11) Receive flow: open without side effect, clipboard denial, explicit copy, ignore, expired/revoked before confirm.
  await cdp.evaluate("document.getElementById('tab-records').click();");
  await sleep(150);
  await cdp.evaluate(`document.querySelector('#devices-records .relay-record-row[data-message-id="${v05.relayId}"]').click()`);
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('app-dialog-title').textContent.includes('接力')", 3000);
  const receiveOpen = await cdp.evaluate("({text:document.querySelector('dialog[open]').innerText, copied:typeof window.__copied === 'undefined' ? null : window.__copied, copyCalls:window.__calls.filter(c => c.url.includes('/copy')).length, ignoreCalls:window.__calls.filter(c => c.url.includes('/ignore')).length, hasCopy:!!document.getElementById('relay-receive-copy'), hasIgnore:!!document.getElementById('relay-receive-ignore')})");
  check("receive_detail_opens_without_copy_or_action", receiveOpen.text.includes("git status --short") && receiveOpen.copied === null && receiveOpen.copyCalls === 0 && receiveOpen.ignoreCalls === 0 && receiveOpen.hasCopy && receiveOpen.hasIgnore, receiveOpen);
  await cdp.evaluate("Object.defineProperty(navigator, 'clipboard', {value:{writeText: async () => { throw new Error('denied'); }}, configurable:true});");
  await cdp.evaluate("document.getElementById('relay-receive-copy').click();");
  await cdp.waitFor("document.getElementById('relay-receive-status').textContent.includes('剪贴板')", 3000);
  const denied = await cdp.evaluate("({status:document.getElementById('relay-receive-status').textContent, copyCalls:window.__calls.filter(c => c.url.includes('/copy')).length, state:window.__relayRecords.find(r => r.message_id === window.__v05.relayId).state})");
  check("receive_clipboard_denial_does_not_confirm_copy", denied.status.includes("剪贴板") && denied.status.includes("未标记") && denied.copyCalls === 0 && denied.state === "pending_confirmation", denied);
  await cdp.evaluate("Object.defineProperty(navigator, 'clipboard', {value:{writeText: async text => { window.__copied = text; }}, configurable:true});");
  await cdp.evaluate("document.getElementById('relay-receive-copy').click();");
  await cdp.waitFor("document.getElementById('relay-receive-status').textContent.includes('已确认复制') || document.querySelector('dialog[open]').innerText.includes('已确认')", 4000);
  const copied = await cdp.evaluate("({copied:window.__copied, copyCalls:window.__calls.filter(c => c.url.includes('/copy')).length, state:window.__relayRecords.find(r => r.message_id === window.__v05.relayId).state, text:document.querySelector('dialog[open]').innerText})");
  check("receive_explicit_copy_writes_clipboard_and_confirms_backend", copied.copied === "git status --short" && copied.copyCalls === 1 && copied.state === "copied" && copied.text.includes("已确认复制"), copied);
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  // Add pending link record and ignore it.
  await cdp.evaluate(`window.__relayRecords.unshift({message_id:"99".repeat(16), direction:"incoming", relay_kind:"link", text:"https://example.org/notes", state:"pending_confirmation", confirmation:"none", executable:false, failed_reason:null, created_ms:Date.now(), updated_ms:Date.now(), expires_at_ms:Date.now()+300000, forceExpired:false}); window.__copied = undefined; document.getElementById('refresh').click();`);
  await cdp.waitFor("document.querySelectorAll('#devices-records .relay-record-row').length >= 2", 4000);
  await cdp.evaluate(`document.querySelector('#devices-records .relay-record-row[data-message-id="99${"9".repeat(30)}"]').click()`);
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('relay-receive-ignore')", 3000);
  await cdp.evaluate("document.getElementById('relay-receive-ignore').click();");
  await cdp.waitFor("document.getElementById('relay-receive-status').textContent.includes('已忽略') || document.getElementById('relay-receive-status').textContent.includes('忽略')", 4000);
  const ignored = await cdp.evaluate("({copied:window.__copied, copyCalls:window.__calls.filter(c => c.url.includes('/copy')).length, ignoreCalls:window.__calls.filter(c => c.url.includes('/ignore')).length, state:window.__relayRecords.find(r => r.message_id === '99'.repeat(16)).state})");
  check("receive_ignore_does_not_copy_or_execute", ignored.copied === undefined && ignored.copyCalls === 1 && ignored.ignoreCalls === 1 && ignored.state === "ignored", ignored);
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  // Expired/revoked before confirm blocks copy and POST.
  await cdp.evaluate(`window.__relayRecords.unshift({message_id:"aa".repeat(16), direction:"incoming", relay_kind:"text", text:"expire-before-copy", state:"pending_confirmation", confirmation:"none", executable:false, failed_reason:null, created_ms:Date.now(), updated_ms:Date.now(), expires_at_ms:Date.now()+300000, forceExpired:false}); document.getElementById('refresh').click();`);
  await cdp.waitFor("document.querySelectorAll('#devices-records .relay-record-row').length >= 3", 4000);
  await cdp.evaluate(`document.querySelector('#devices-records .relay-record-row[data-message-id="aa${"a".repeat(30)}"]').click()`);
  await cdp.waitFor("!!document.querySelector('dialog[open]') && document.getElementById('relay-receive-copy')", 3000);
  await cdp.evaluate(`window.__relayRecords.find(r => r.message_id === 'aa'.repeat(16)).forceExpired = true;`);
  const copyBeforeExpired = await cdp.evaluate("window.__calls.filter(c => c.url.includes('/copy')).length");
  await cdp.evaluate("document.getElementById('relay-receive-copy').click();");
  await cdp.waitFor("document.getElementById('relay-receive-status').textContent.includes('过期') || document.getElementById('relay-receive-status').textContent.includes('不可')", 4000);
  const expiredBeforeCopy = await cdp.evaluate("({status:document.getElementById('relay-receive-status').textContent, copyCalls:window.__calls.filter(c => c.url.includes('/copy')).length})");
  check("receive_expired_or_revoked_before_confirm_blocks_copy", (expiredBeforeCopy.status.includes("过期") || expiredBeforeCopy.status.includes("不可")) && expiredBeforeCopy.copyCalls === copyBeforeExpired, expiredBeforeCopy);
  await cdp.evaluate("document.getElementById('app-dialog-close').click();");
  await sleep(120);

  // 12) Manual pairing preserved + narrow viewport no horizontal overflow.
  await cdp.evaluate("document.getElementById('nav-messages').click(); document.getElementById('add-device').click();");
  await cdp.waitFor("!!document.querySelector('dialog[open]')", 3000);
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(b => b.innerText.includes('添加设备')).click();");
  await cdp.waitFor("document.getElementById('app-dialog-title').textContent === '添加设备'", 3000);
  await cdp.evaluate("Array.from(document.querySelectorAll('dialog[open] .entry')).find(b => b.innerText.includes('手动连接与配对')).click();");
  await cdp.waitFor("document.getElementById('page-devices').hidden === false && document.getElementById('device-connect').hidden === false && document.activeElement && document.activeElement.id === 'connect-code'", 4000);
  const pairing = await cdp.evaluate("({view:document.getElementById('app').getAttribute('data-view'), active:document.activeElement.id, preview:document.getElementById('connect-preview').textContent, confirm:document.getElementById('connect-confirm').textContent, cancel:document.getElementById('connect-cancel').textContent, trust:window.__calls.filter(c => c.url.includes('/runtime/trust')).length})");
  check("manual_pairing_still_requires_mutual_verification_no_auto_trust", pairing.view === "devices" && pairing.active === "connect-code" && pairing.preview.includes("预览") && pairing.confirm.includes("核对码一致") && pairing.cancel.includes("取消") && pairing.trust === 0, pairing);
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 760, height: 700, deviceScaleFactor: 1, mobile: false });
  await sleep(160);
  await cdp.evaluate("document.getElementById('nav-directory').click()");
  await sleep(120);
  const narrowDirectory = await cdp.evaluate("({overflow:document.getElementById('page-directory').scrollWidth <= window.innerWidth + 1 && document.documentElement.scrollWidth <= window.innerWidth + 1, width:window.innerWidth})");
  await cdp.evaluate("document.getElementById('nav-devices').click()");
  await sleep(120);
  const narrowDevices = await cdp.evaluate("({overflow:document.getElementById('page-devices').scrollWidth <= window.innerWidth + 1 && document.documentElement.scrollWidth <= window.innerWidth + 1, width:window.innerWidth})");
  check("directory_and_devices_fit_narrow_viewport_without_horizontal_overflow", narrowDirectory.overflow && narrowDevices.overflow, { narrowDirectory, narrowDevices });

  console.log("V05_DIRECTORY_DEVICES_RESULT " + JSON.stringify({ ok: true, checks: checks.map(c => ({ name: c.name, ok: c.ok })) }));
} catch (error) {
  console.log("V05_DIRECTORY_DEVICES_RESULT " + JSON.stringify({ ok: false, error: String(error.message || error), checks }));
  process.exitCode = 1;
} finally {
  try { await browser?.close(); } catch {}
  try { rmSync(dir, { recursive: true, force: true }); } catch {}
}
