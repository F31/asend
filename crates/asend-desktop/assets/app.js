(function () {
  "use strict";
  var statusEl = document.getElementById("status");
  var countsEl = document.getElementById("counts");
  var deliveriesEl = document.getElementById("deliveries");
  var updatedEl = document.getElementById("updated");
  var refresh = document.getElementById("refresh");
  var listColumn = document.getElementById("list-column");
  var pageTitle = document.getElementById("page-title");
  var pageSubtitle = document.getElementById("page-subtitle");
  var pageMeta = {
    messages: ["消息", "统一会话、投递与设备接力"],
    directory: ["通讯录", "联系人、群组、设备与助手入口"],
    devices: ["我的设备", "设备接力、配对、运行时与同步配置"],
    files: ["文件", "文件任务、暂停继续与保存证据"],
    notifications: ["通知", "群公告、确认与提醒"],
    settings: ["设置", "通知与声音、同步与平台适配"],
    profile: ["我的", "本机助手、成员权限与托管恢复状态"]
  };
  var navMap = {
    "nav-messages": "messages",
    "nav-directory": "directory",
    "nav-devices": "devices",
    "nav-files": "files",
    "nav-notifications": "notifications",
    "nav-settings": "settings",
    "nav-profile": "profile"
  };
  function showPage(name) {
    if (!Object.prototype.hasOwnProperty.call(pageMeta, name)) return;
    Object.keys(navMap).forEach(function (id) {
      var button = document.getElementById(id);
      if (button) {
        button.className = (navMap[id] === name ? (id === "nav-profile" ? "avatar-btn active" : id === "nav-settings" ? "icon-btn active" : "nav-btn active") : (id === "nav-profile" ? "avatar-btn" : id === "nav-settings" ? "icon-btn" : "nav-btn"));
        if (typeof button.setAttribute === "function") {
          if (navMap[id] === name) button.setAttribute("aria-current", "page");
          else button.setAttribute("aria-current", "false");
        }
      }
    });
    Object.keys(pageMeta).forEach(function (key) {
      var page = document.getElementById("page-" + key);
      if (page) page.hidden = key !== name;
    });
    ui("app").setAttribute("data-view",name);
    if (listColumn) listColumn.hidden = name !== "messages";
    if (pageTitle) pageTitle.textContent = pageMeta[name][0];
    if (pageSubtitle) pageSubtitle.textContent = pageMeta[name][1];
  }
  Object.keys(navMap).forEach(function (id) {
    var button = document.getElementById(id);
    if (button) button.addEventListener("click", function () {
      showPage(navMap[id]);
      if (id === "nav-messages") ui("app").setAttribute("data-chat","list");
      if (id === "nav-devices") deviceTab("devices");
    });
  });
  var quickSend = document.getElementById("devices-quick-send");
  if (quickSend) quickSend.addEventListener("click", function () {
    showPage("messages");
    openOptions("targets");
  });
  var quickConnect = document.getElementById("devices-quick-connect");
  if (quickConnect) quickConnect.addEventListener("click", function () {
    deviceTab("connect");
    var target = document.getElementById("connect-title");
    if (target && typeof target.scrollIntoView === "function") target.scrollIntoView({ block: "start" });
  });
  showPage("messages");
  var quickFilter = document.getElementById("quick-filter");
  var tokenEl = document.querySelector('meta[name="asend-token"]');
  var token = tokenEl ? tokenEl.content : "";
  var prefsDoc = null;
  var prefsStatus = document.getElementById("prefs-status");
  var platformStatus = document.getElementById("platform-status");
  var filePickStatus = document.getElementById("file-pick-status");
  var inboxUnreadCount = 0;
  var relayPendingCount = 0;
  var volumeEl = document.getElementById("pref-volume");
  var volumeValue = document.getElementById("pref-volume-value");
  var noticesEl = document.getElementById("notices");
  var noticeStatus = document.getElementById("notice-status");
  var noticeIdEl = document.getElementById("notice-id");
  var noticeConversationEl = document.getElementById("notice-conversation");
  var noticeBodyEl = document.getElementById("notice-body");
  var noticesCache = [];
  var projectionsEl = document.getElementById("projections");
  var directoryEl = document.getElementById("directory");
  var nearbyScan = document.getElementById("nearby-scan");
  var nearbyStatus = document.getElementById("nearby-status");
  var nearbyList = document.getElementById("nearby-list");
  var devicesEl = document.getElementById("devices");
  var flowsEl = document.getElementById("flows");
  var filesEl = document.getElementById("files");
  var filesEventsEl = document.getElementById("files-events");
  var filesMessage = document.getElementById("files-message");
  var inboxEl = document.getElementById("inbox");
  var assistantEl = document.getElementById("assistant");
  var membersEl = document.getElementById("members");
  var runtimeInfoEl = document.getElementById("runtime-info");
  var connectResult = document.getElementById("connect-result");
  var sendStatus = document.getElementById("send-status");
  var groupStatus = document.getElementById("group-status");
  var relayList = document.getElementById("relay-list");
  var relayStatus = document.getElementById("relay-status");
  var relaySettingsStatus = document.getElementById("relay-settings-status");
  var relaySettingsRevision = 0;
  var latestRelayCopy = null;
  var connectStatus = document.getElementById("connect-status");
  var connectSessionStatus = document.getElementById("connect-session-status");
  var connectSessionId = "";
  var connectSessionData = null;
  var runtimeMessage = document.getElementById("runtime-message");
  var memberStatus = document.getElementById("member-status");
  var assistantStatus = document.getElementById("assistant-status");
  var inboxDraftsEl = document.getElementById("inbox-drafts");
  var inboxStatus = document.getElementById("inbox-status");
  var inboxFilter = "all";
  var prefBoxes = {
    notifications_enabled: document.getElementById("pref-notifications"),
    sound_enabled: document.getElementById("pref-sound"),
    show_preview: document.getElementById("pref-preview"),
    suppress_multi_device: document.getElementById("pref-suppress"),
    do_not_disturb: document.getElementById("pref-dnd"),
    taskbar_flash: document.getElementById("pref-taskbar"),
    badge_enabled: document.getElementById("pref-badge"),
  };

  function el(tag, cls, text) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function renderCounts(counts) {
    countsEl.replaceChildren();
    countsEl.append(el("div", "", "消息 " + counts.messages));
    countsEl.append(el("div", "", "投递 " + counts.deliveries));
    countsEl.append(el("div", "", "回执证据 " + counts.receipt_evidence));
  }

  function renderDeliveries(deliveries) {
    deliveriesEl.replaceChildren();
    if (!deliveries.length) {
      deliveriesEl.append(el("div", "empty", "暂无投递记录"));
      return;
    }
    deliveries.forEach(function (d) {
      var card = el("div", "delivery");
      var top = el("div", "top");
      top.append(el("strong", "", d.message));
      top.append(el("span", "state", d.state));
      card.append(top);
      card.append(el("div", "meta", "结果 " + (d.result === null ? "无" : d.result)));
      card.append(el("div", "meta", "端点 " + d.endpoint));
      card.append(el("div", "meta", "目标 " + d.target_domain + " / " + d.target_peer));
      deliveriesEl.append(card);
    });
  }

  function missingStore(data) {
    return data && data.error && data.error.code === "DB_ERROR" && data.error.message === "db not found";
  }
  async function load() {
    refresh.disabled = true;
    statusEl.className = "status";
    statusEl.textContent = "读取中…";
    try {
      var response = await fetch("/api/v1/snapshot?limit=100", {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      if (!response.ok) {
        var failure = await response.json().catch(function () { return null; });
        if (missingStore(failure)) {
          statusEl.className = "status";
          statusEl.textContent = "尚未找到消息库，请确认数据目录或连接设备";
          countsEl.replaceChildren();
          deliveriesEl.replaceChildren();
          return;
        }
        var code = failure && failure.error ? failure.error.code : "HTTP " + response.status;
        throw new Error(code);
      }
      var data = await response.json();
      renderCounts(data.counts);
      renderDeliveries(data.deliveries);
      statusEl.className = "status ok";
      statusEl.textContent = "已连接本机后端（只读 · API v" + data.api_version + "）";
      updatedEl.textContent = "更新于 " + new Date().toLocaleTimeString();
    } catch (error) {
      statusEl.className = "status error";
      statusEl.textContent = "读取失败：" + (error && error.message ? error.message : "未知错误");
    } finally {
      refresh.disabled = false;
    }
  }


  function applyPreferences(doc) {
    prefsDoc = doc;
    var alerts = doc.preferences.alerts;
    Object.keys(prefBoxes).forEach(function (key) {
      prefBoxes[key].checked = !!alerts[key];
    });
    volumeEl.value = doc.preferences.audio.volume;
    volumeValue.textContent = doc.preferences.audio.volume + "%";
    prefsStatus.className = "";
    prefsStatus.textContent = "已载入修订 " + doc.revision;
  }


  const TONE_FREQUENCIES = {
    "清泉": 660,
    "轻叩": 520,
    "双铃": 880,
    "上扬": 780,
    "星点": 990,
    "回声": 440,
  };

  function playTestTone() {
    platformStatus.className = "";
    if (!prefsDoc) {
      platformStatus.textContent = "偏好尚未载入";
      return;
    }
    var alerts = prefsDoc.preferences.alerts;
    var audio = prefsDoc.preferences.audio;
    if (alerts.do_not_disturb) {
      platformStatus.textContent = "请勿打扰已开启，未播放测试音";
      return;
    }
    if (!alerts.sound_enabled || audio.volume <= 0) {
      platformStatus.textContent = "声音提醒已关闭或音量为 0";
      return;
    }
    var toneName = (audio.tones && audio.tones.personal_message) || "清泉";
    if (toneName === "静音") {
      platformStatus.textContent = "当前提示音为静音";
      return;
    }
    var AudioCtor = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtor) {
      platformStatus.textContent = "浏览器音频不可用";
      return;
    }
    try {
      var context = new AudioCtor();
      var oscillator = context.createOscillator();
      var gain = context.createGain();
      oscillator.type = "sine";
      oscillator.frequency.value = TONE_FREQUENCIES[toneName] || 660;
      gain.gain.value = (audio.volume / 100) * 0.2;
      oscillator.connect(gain);
      gain.connect(context.destination);
      oscillator.start();
      oscillator.stop(context.currentTime + 0.15);
      if (typeof context.close === "function") setTimeout(function () { context.close(); }, 300);
      platformStatus.textContent = "已试听提示音（用户触发，音量 " + audio.volume + "%）";
    } catch (_) {
      platformStatus.textContent = "浏览器音频播放失败";
    }
  }

  var attentionTimer = null;
  var attentionFlip = false;
  var currentTodoTitle = "";

  function stopAttention() {
    if (attentionTimer) {
      clearInterval(attentionTimer);
      attentionTimer = null;
    }
    attentionFlip = false;
  }

  function syncAttention() {
    var reduced = typeof window.matchMedia === "function" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (document.hidden && currentTodoTitle && !reduced) {
      if (!attentionTimer) {
        attentionTimer = setInterval(function () {
          attentionFlip = !attentionFlip;
          document.title = attentionFlip ? "● " + currentTodoTitle : currentTodoTitle;
        }, 1000);
      }
    } else {
      stopAttention();
      document.title = currentTodoTitle || "asend 桌面端";
    }
  }

  document.addEventListener("visibilitychange", syncAttention);

  async function syncBadge() {
    platformStatus.className = "";
    var count = inboxUnreadCount + relayPendingCount;
    if (!navigator.setAppBadge || typeof navigator.setAppBadge !== "function") {
      platformStatus.textContent = "应用角标 API 不可用";
      return;
    }
    try {
      await navigator.setAppBadge(count);
      currentTodoTitle = count > 0 ? "(" + count + ") asend 桌面端" : "";
      syncAttention();
      platformStatus.textContent = "已同步待办角标：" + count;
    } catch (_) {
      platformStatus.textContent = "应用角标设置失败";
    }
  }

  async function testNotification() {
    platformStatus.className = "";
    if (!prefsDoc) {
      platformStatus.textContent = "偏好尚未载入";
      return;
    }
    if (prefsDoc.preferences.alerts.do_not_disturb) {
      platformStatus.textContent = "请勿打扰已开启，未发送测试通知";
      return;
    }
    if (typeof Notification === "undefined") {
      platformStatus.textContent = "系统通知 API 不可用";
      return;
    }
    try {
      var permission = Notification.permission;
      if (permission === "default") {
        permission = await Notification.requestPermission();
      }
      if (permission !== "granted") {
        platformStatus.textContent = "系统通知权限未授予";
        return;
      }
      var notice = new Notification("asend", {
        body: "测试通知（用户触发，不含消息正文）",
        silent: !prefsDoc.preferences.alerts.sound_enabled,
      });
      notice.onclick = function () {
        if (typeof window.focus === "function") window.focus();
        focusLatestRelay().then(function (focused) {
          platformStatus.textContent = focused
            ? "已点击测试通知：定位到最新待确认接力，仍需用户显式复制"
            : "已点击测试通知：暂无待确认接力，仅聚焦窗口";
          if (!focused) {
            var inbox = document.getElementById("inbox");
            if (inbox && typeof inbox.focus === "function") inbox.focus();
          }
        });
      };
      platformStatus.textContent = "已发送测试通知（不含消息正文）";
    } catch (_) {
      platformStatus.textContent = "系统通知发送失败";
    }
  }
  document.getElementById("test-tone").addEventListener("click", playTestTone);
  document.getElementById("set-badge").addEventListener("click", syncBadge);
  document.getElementById("test-notification").addEventListener("click", testNotification);
  document.getElementById("platform-file").addEventListener("change", function (event) {
    var file = event.target.files && event.target.files[0];
    if (!file) {
      filePickStatus.textContent = "未选择文件";
      return;
    }
    filePickStatus.textContent = "仅本地选择：" + file.name + " · " + file.size + " 字节 · " + (file.type || "未知类型") + "；不上传、不读取内容";
  });

  async function loadPreferences() {
    try {
      var response = await fetch("/api/v1/preferences", {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      if (!response.ok) {
        var failure = await response.json().catch(function () { return null; });
        throw new Error(failure && failure.error ? failure.error.code : "HTTP " + response.status);
      }
      applyPreferences(await response.json());
    } catch (error) {
      prefsStatus.className = "error";
      prefsStatus.textContent = "偏好读取失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  async function savePreferences() {
    if (!prefsDoc) return;
    var save = document.getElementById("save-prefs");
    save.disabled = true;
    prefsStatus.className = "";
    prefsStatus.textContent = "保存中…";
    var prefs = JSON.parse(JSON.stringify(prefsDoc.preferences));
    Object.keys(prefBoxes).forEach(function (key) {
      prefs.alerts[key] = !!prefBoxes[key].checked;
    });
    prefs.audio.volume = Number(volumeEl.value);
    try {
      var response = await fetch("/api/v1/preferences", {
        method: "PUT",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({ base_revision: prefsDoc.revision, preferences: prefs }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      applyPreferences(data);
      prefsStatus.textContent = "已保存修订 " + data.revision;
    } catch (error) {
      prefsStatus.className = "error";
      prefsStatus.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
    } finally {
      save.disabled = false;
    }
  }

  volumeEl.addEventListener("input", function () {
    volumeValue.textContent = volumeEl.value + "%";
  });
  document.getElementById("save-prefs").addEventListener("click", savePreferences);


  function newOperationId() {
    if (window.crypto && typeof window.crypto.randomUUID === "function") {
      return window.crypto.randomUUID();
    }
    return "op-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  }

  function renderNotices(notices) {
    noticesCache = notices;
    noticesEl.replaceChildren();
    if (!notices.length) {
      noticesEl.append(el("div", "empty", "暂无公告"));
      return;
    }
    notices.forEach(function (notice) {
      var card = el("div", "notice-card");
      var top = el("div", "top");
      top.append(el("strong", "", notice.notice_id + " · 第 " + notice.version + " 版"));
      top.append(el("span", "state", notice.needs_acknowledgement ? "待确认" : "已确认"));
      card.append(top);
      if (notice.conversation_id) card.append(el("div", "meta", "会话范围 " + notice.conversation_id));
      card.append(el("p", "", notice.body));
      var ackText = notice.acknowledged_version === null
        ? "尚未确认"
        : "已确认第 " + notice.acknowledged_version + " 版";
      card.append(el("div", "meta", ackText + " · 更新于 " + new Date(notice.updated_ms).toLocaleString()));
      if (notice.needs_acknowledgement) {
        var ackButton = el("button", "", "确认已知悉第 " + notice.version + " 版");
        ackButton.type = "button";
        ackButton.addEventListener("click", function () {
          acknowledgeNotice(notice.notice_id, notice.version);
        });
        card.append(ackButton);
      }
      noticesEl.append(card);
    });
  }

  async function loadNotices() {
    try {
      var response = await fetch("/api/v1/notices", {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      renderNotices(data.notices);
      noticeStatus.className = "";
      noticeStatus.textContent = "待确认 " + data.pending_acknowledgement + " 条";
    } catch (error) {
      noticeStatus.className = "error";
      noticeStatus.textContent = "公告读取失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  function useCurrentNoticeConversation() {
    if (!active) {
      noticeStatus.className = "error";
      noticeStatus.textContent = "请先选择会话";
      return;
    }
    noticeConversationEl.value = active.conversation_id;
    noticeStatus.className = "";
    noticeStatus.textContent = "已填入当前会话，可留空改为全局公告";
  }

  async function publishNotice() {
    var noticeId = noticeIdEl.value.trim();
    var noticeConversation = noticeConversationEl ? noticeConversationEl.value.trim() : "";
    var body = noticeBodyEl.value.trim();
    if (!noticeId || !body) {
      noticeStatus.className = "error";
      noticeStatus.textContent = "请填写公告 ID 与正文";
      return;
    }
    if (noticeConversation && !/^[0-9a-fA-F]{32}$/.test(noticeConversation)) {
      noticeStatus.className = "error";
      noticeStatus.textContent = "会话 ID 必须为32位十六进制或留空";
      return;
    }
    var existing = noticesCache.find(function (item) { return item.notice_id === noticeId; });
    var baseVersion = existing ? existing.version : 0;
    noticeStatus.className = "";
    noticeStatus.textContent = "发布中…";
    try {
      var response = await fetch("/api/v1/notices", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify(Object.assign({
          operation_id: newOperationId(),
          notice_id: noticeId,
          base_version: baseVersion,
          body: body,
        }, noticeConversation ? { conversation_id: noticeConversation.toLowerCase() } : {})),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      noticeStatus.textContent = "已发布 " + noticeId + " 第 " + data.version + " 版";
      noticeBodyEl.value = "";
      await loadNotices();
    } catch (error) {
      noticeStatus.className = "error";
      noticeStatus.textContent = "发布失败：" + (error && error.message ? error.message : "未知错误");
      if (error && error.message === "VERSION_CONFLICT") await loadNotices();
    }
  }

  async function acknowledgeNotice(noticeId, version) {
    noticeStatus.className = "";
    noticeStatus.textContent = "确认中…";
    try {
      var response = await fetch("/api/v1/notices/" + encodeURIComponent(noticeId) + "/ack", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({ operation_id: newOperationId(), version: version }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      noticeStatus.textContent = "已确认 " + noticeId + " 第 " + data.version + " 版";
      await loadNotices();
    } catch (error) {
      noticeStatus.className = "error";
      noticeStatus.textContent = "确认失败：" + (error && error.message ? error.message : "未知错误");
      if (error && error.message === "VERSION_CONFLICT") await loadNotices();
    }
  }





  function ui(id) { return document.getElementById(id); }
  function click(id, fn) { ui(id).addEventListener("click", fn); }
  const drafts = new Map();
  const draftDirty = new Set();
  const draftTimers = new Map();
  let active = null, devices = [], threads = [], inboxRequest = 0, directoryRequest = 0;
  const editor = ui("send-text");
  function threadKey() { return active ? active.conversation_id : "new"; }
  async function flushDraft(conversationId) {
    const timer = draftTimers.get(conversationId);
    if (timer) clearTimeout(timer);
    draftTimers.delete(conversationId);
    const text = drafts.get(conversationId) || "";
    try {
      var response = await fetch("/api/v1/conversations/" + encodeURIComponent(conversationId) + "/draft", {
        method: "PUT",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({ text: text }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      if ((drafts.get(conversationId) || "") === text) draftDirty.delete(conversationId);
    } catch (error) {
      if (active && active.conversation_id === conversationId) {
        sendStatus.className = "error";
        sendStatus.textContent = "草稿保存失败：" + (error && error.message ? error.message : "未知错误");
      }
    }
  }
  function rememberDraft(conversationId, text) {
    if (text) drafts.set(conversationId, text);
    else drafts.delete(conversationId);
    draftDirty.add(conversationId);
    const previous = draftTimers.get(conversationId);
    if (previous) clearTimeout(previous);
    draftTimers.set(conversationId, setTimeout(function () {
      draftTimers.delete(conversationId);
      flushDraft(conversationId);
    }, 400));
  }
  function deviceName(d) { return "设备 " + d.endpoint_id.slice(0, 8); }
  function matches(c, d) {
    if (c.device) return c.device.endpoint_id === d.endpoint_id && c.device.peer_id === d.peer_id && c.device.domain_id === d.domain_id;
    if (Array.isArray(c.participants) && c.participants.length) {
      return c.participants.some(p => p.domain_id === d.domain_id && p.peer_id === d.peer_id);
    }
    return Array.isArray(c.messages) && c.messages.length && c.messages.every(m => m.counterparty &&
      m.counterparty.domain_id === d.domain_id && m.counterparty.peer_id === d.peer_id);
  }
  function endpoints(c) { return devices.filter(d => matches(c, d)); }
  function title(c) {
    const list = endpoints(c);
    if (c.device && !list.length) return "设备绑定已失效";
    const participants = Array.isArray(c.participants) ? c.participants : [];
    const named = participants.find(p => p.display_name && (!list.length || list.some(d => d.domain_id === p.domain_id && d.peer_id === p.peer_id)));
    if (named) return named.display_name;
    return list.length === 1 ? deviceName(list[0]) : "会话 " + c.conversation_id.slice(0, 10);
  }
  function target(d) {
    ui("send-target-domain").value = d ? d.domain_id : "";
    ui("send-target-peer").value = d ? d.peer_id : "";
    ui("send-target-endpoint").value = d ? d.endpoint_id : "";
    ui("send-addr").value = "";
    ui("target-help").textContent = d ? "当前目标 · "+deviceName(d)+"，请核对连接地址" : "请选择有效绑定";
    ui("send-button").disabled = !d;
    ui("relay-send").disabled = !d;
  }
  function openOptions(id) {
    showPage("messages");
    ui("app").setAttribute("data-chat", "open");
    ui("app").setAttribute("data-info","auto");
    ui("options").hidden = false;
    ui("advanced").open = id === "advanced";
    ui("relay-preview").textContent = editor.value ? "待接力 · "+editor.value.slice(0,100)+(editor.value.length>100?"…":"") : "请在消息输入框填写接力内容";
    ui("options").scrollTop = 0;
    if (id && ui(id).scrollIntoView) ui(id).scrollIntoView({block:"nearest"});
    ui("close-options").focus({preventScroll:true});
  }
  function closeOptions() { ui("options").hidden = true; ui("relay-preview").textContent = ""; editor.focus(); }
  function revealThread() {
    ui("app").setAttribute("data-chat","open");
    ui("app").setAttribute("data-info","auto");
    ui("options").hidden = true;
  }
  let historyRequest = 0;
  let detailRequest = 0;
  var loadOlderButton = document.getElementById("load-older");
  var loadingOlder = false;
  async function loadConversationDetail(c) {
    const seq = ++detailRequest;
    try {
      var response = await fetch("/api/v1/conversations/" + encodeURIComponent(c.conversation_id), {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (seq !== detailRequest || !response.ok || !data) return;
      const targetThread = threads.find(t => t.conversation_id === c.conversation_id);
      if (targetThread) targetThread.detail = data;
      if (active && active.conversation_id === c.conversation_id) {
        active.detail = data;
        drawThread();
      }
    } catch (_) {}
  }
  async function loadHistory(c) {
    const seq = ++historyRequest;
    try {
      var response = await fetch("/api/v1/conversations/" + encodeURIComponent(c.conversation_id) + "/messages?limit=100", {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (seq !== historyRequest) return;
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      const targetThread = threads.find(t => t.conversation_id === c.conversation_id);
      if (targetThread) {
        targetThread.messages = data.messages || [];
        targetThread.has_more = data.has_more === true;
        targetThread.next = data.next || null;
      }
      if (active && active.conversation_id === c.conversation_id) {
        active.messages = data.messages || [];
        active.has_more = data.has_more === true;
        active.next = data.next || null;
        drawThread();
      }
    } catch (error) {
      if (seq !== historyRequest) return;
      if (active && active.conversation_id === c.conversation_id) {
        active.messages = [];
        drawThread();
        sendStatus.className = "error";
        sendStatus.textContent = "历史读取失败：" + (error && error.message ? error.message : "未知错误");
      }
    }
  }
  async function loadOlderMessages() {
    if (!active || loadingOlder || !active.has_more || !active.next) return;
    const c = active;
    loadingOlder = true;
    if (loadOlderButton) loadOlderButton.disabled = true;
    try {
      const url = "/api/v1/conversations/" + encodeURIComponent(c.conversation_id) +
        "/messages?limit=100&before_ms=" + encodeURIComponent(c.next.before_ms) +
        "&before_id=" + encodeURIComponent(c.next.before_id);
      var response = await fetch(url, { cache: "no-store", headers: { "X-Asend-Token": token } });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      const targetThread = threads.find(t => t.conversation_id === c.conversation_id);
      const older = Array.isArray(data.messages) ? data.messages : [];
      const merged = older.concat(Array.isArray(c.messages) ? c.messages : []);
      c.messages = merged;
      c.has_more = data.has_more === true;
      c.next = data.next || null;
      if (targetThread) {
        targetThread.messages = merged;
        targetThread.has_more = c.has_more;
        targetThread.next = c.next;
      }
      if (active && active.conversation_id === c.conversation_id) {
        drawThread();
        if (ui("timeline")) ui("timeline").scrollTop = Math.max(0, older.length * 48);
      }
    } catch (error) {
      sendStatus.className = "error";
      sendStatus.textContent = "更早消息读取失败：" + (error && error.message ? error.message : "未知错误");
    } finally {
      loadingOlder = false;
      if (loadOlderButton) loadOlderButton.disabled = false;
    }
  }
  function selectThread(c) {
    if (threadKey() !== c.conversation_id) {
      const previousKey = active ? active.conversation_id : null;
      if (previousKey) {
        if (editor.value) drafts.set(previousKey, editor.value);
        else drafts.delete(previousKey);
        if (draftDirty.has(previousKey)) flushDraft(previousKey);
      }
      active = c;
      editor.value = drafts.get(c.conversation_id) || "";
      sendStatus.textContent = "Enter 发送 · Shift + Enter 换行";
      sendStatus.className = "";
      const list = endpoints(c);
      target(list.length === 1 ? list[0] : null);
    }
    active = c;
    if (!Array.isArray(active.messages)) active.messages = [];
    if (loadOlderButton) loadOlderButton.hidden = !(active.has_more && active.next);
    revealThread();
    drawThread();
    applyQuickFilter();
    loadHistory(active);
    loadConversationDetail(active);
  }
  function messageLabel(m) {
    const type = m.content_type || "";
    if (type === "application/vnd.asend.resource" || m.resource_transfer_id) return "文件引用";
    if (type === "text/plain") return "文本消息";
    if (type.startsWith("image/")) return "图片消息";
    return type || "消息";
  }
  function messageBody(m) {
    if (m.resource_transfer_id) return "文件引用 " + m.resource_transfer_id.slice(0, 16);
    return typeof m.text === "string" ? m.text : messageLabel(m);
  }
  async function saveContact(profile, displayName) {
    var response = await fetch("/api/v1/contacts/" + profile.domain_id + "/" + profile.peer_id, {
      method: "PUT",
      cache: "no-store",
      headers: { "Content-Type": "application/json", "X-Asend-Token": token },
      body: JSON.stringify({ display_name: displayName }),
    });
    var data = await response.json().catch(function () { return null; });
    if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
    return data && data.contact ? data.contact : null;
  }
  function contactForm(profile) {
    var label = el("label", "", "联系人备注 ");
    var input = el("input", "");
    input.type = "text";
    input.maxLength = 64;
    input.value = profile.display_name || "";
    input.placeholder = "仅本机可见";
    var save = el("button", "", "保存备注");
    save.type = "button";
    var status = el("span", "meta", "");
    save.addEventListener("click", async function () {
      status.className = "meta";
      status.textContent = "保存中…";
      try {
        var saved = await saveContact(profile, input.value.trim() || null);
        var displayName = saved ? saved.display_name : (input.value.trim() || null);
        [active].concat(threads).forEach(function (item) {
          if (!item) return;
          (item.participants || []).forEach(function (p) {
            if (p.domain_id === profile.domain_id && p.peer_id === profile.peer_id) p.display_name = displayName;
          });
          if (item.detail && Array.isArray(item.detail.participants)) {
            item.detail.participants.forEach(function (p) {
              if (p.domain_id === profile.domain_id && p.peer_id === profile.peer_id) p.display_name = displayName;
            });
          }
        });
        drawThread();
        applyQuickFilter();
      } catch (error) {
        status.className = "error";
        status.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
      }
    });
    label.append(input);
    return [label, save, status];
  }
  function drawThread() {
    const history = ui("timeline"), info = ui("participant");
    if (loadOlderButton) {
      loadOlderButton.hidden = !active || !(active.has_more && active.next);
      loadOlderButton.textContent = "加载更早消息";
    }
    history.replaceChildren();
    info.replaceChildren();
    if (!active) {
      history.append(el("div","welcome","选择会话，或从我的设备开始投送"));
      info.append(el("p","meta","选择会话后查看对端信息"));
      return;
    }
    const list = endpoints(active);
    ui("thread-name").textContent = title(active);
    ui("thread-icon").textContent = list.length ? "▣" : active.conversation_id.slice(0,2).toUpperCase();
    ui("thread-summary").textContent = list.length === 1 ? "已验证绑定 · 在线状态未知" : "请选择唯一有效的设备绑定";
    ui("read-local").hidden = !active.unread_count;
    const historyMessages = Array.isArray(active.messages) ? active.messages : [];
    info.append(el("strong","",title(active)),el("p","meta",historyMessages.length+" 条已加载消息 · "+active.unread_count+" 条未读"));
    const profiles = active.detail && Array.isArray(active.detail.participants) ? active.detail.participants : [];
    profiles.forEach(function (profile) {
      info.append(el("p", "meta", "成员 " + (profile.display_name || (profile.domain_id.slice(0, 8) + " / " + profile.peer_id.slice(0, 8))) + (profile.display_name ? " · 本地备注" : "")));
    });
    if (profiles.length) {
      const contact = profiles.find(p => list.some(d => d.domain_id === p.domain_id && d.peer_id === p.peer_id)) || profiles[profiles.length - 1];
      contactForm(contact).forEach(node => info.append(node));
    }
    list.forEach(d => {
      const identity = el("details");
      identity.append(el("summary","","查看设备标识"),el("p","meta","端点 "+d.endpoint_id));
      info.append(identity);
    });
    const detail = active.detail;
    if (detail) {
      if (Array.isArray(detail.members) && detail.members.length) {
        info.append(el("p","meta","群成员 " + detail.members.length));
        detail.members.forEach(member => {
          info.append(el("p","meta", member.domain_id.slice(0,8) + " / " + member.peer_id.slice(0,8) + " · " + (member.revoked ? "已撤销" : member.effective)));
        });
      }
      if (Array.isArray(detail.notices) && detail.notices.length) {
        detail.notices.forEach(notice => {
          info.append(el("p","meta","公告 " + notice.notice_id + " 第 " + notice.version + " 版" + (notice.needs_acknowledgement ? " · 待确认" : "")));
        });
      }
      if (detail.files && detail.files.state === "available") {
        if (Array.isArray(detail.files.items) && detail.files.items.length) {
          info.append(el("p","meta","共享文件 " + detail.files.items.length));
          detail.files.items.forEach(file => {
            info.append(el("p","meta","文件任务 " + file.transfer_id.slice(0,8) + " · " + file.state + " · " + file.file_count + " 个文件"));
          });
        } else {
          info.append(el("p","meta","该会话暂无共享文件任务"));
        }
      } else if (detail.files && detail.files.state === "unavailable") {
        info.append(el("p","meta","共享文件关联尚未接入"));
      }
    }
    info.append(el("p","meta","历史仅本机可见；标记已读仅在本机生效，不等同对端已读。"));
    if (!historyMessages.length) history.append(el("div","welcome","输入内容，确认目标后发送"));
    historyMessages.forEach(m => {
      const out = m.direction === "outgoing";
      const row = el("div",out ? "event outgoing" : "event");
      const body = el("div");
      const time = new Date(m.created_ms).toLocaleString("zh-CN");
      body.append(el("small","",(out ? "我" : "对端")+"　"+time),
        el("div","bubble",messageBody(m)+" · "+({1:"尽力发送",2:"要求接受回执",3:"要求投递回执"}[m.delivery]||"无等级")+(m.unread ? " · 未读" : "")));
      row.append(el("span","portrait",out ? "我" : ui("thread-icon").textContent),body);
      history.append(row);
    });
    history.scrollTop = history.scrollHeight;
  }
  function applyQuickFilter() {
    const query = quickFilter.value.trim().toLowerCase();
    inboxEl.replaceChildren();
    threads.forEach(c => {
      const list = endpoints(c);
      if (inboxFilter === "devices" && !list.length) return;
      if (!(title(c)+" "+c.conversation_id+" "+list.map(d=>d.endpoint_id).join(" ")).toLowerCase().includes(query)) return;
      const row = el("button",threadKey() === c.conversation_id ? "thread selected" : "thread");
      const body = el("span");
      const last = c.last_message || (c.messages && c.messages.length ? c.messages[c.messages.length-1] : null);
      body.append(el("strong","",title(c)),el("small","",last ? ((last.direction === "outgoing" ? "发出" : "收到")+" · "+(last.preview || messageLabel(last))) : "暂无消息"));
      const meta = el("small","",last && last.created_ms ? new Date(last.created_ms).toLocaleTimeString("zh-CN",{hour:"2-digit",minute:"2-digit"}) : "");
      if (c.unread_count) meta.append(el("b","badge",String(c.unread_count)));
      row.append(el("span","portrait",list.length ? "▣" : c.conversation_id.slice(0,2).toUpperCase()), body, meta);
      row.addEventListener("click",()=>selectThread(c));
      inboxEl.append(row);
    });
    if (!inboxEl.children.length) inboxEl.append(el("div","empty",query ? "没有匹配的会话" : "暂无会话"));
  }
  async function chooseDevice(d) {
    showPage("messages");
    const existing = threads.filter(c=>matches(c,d));
    if (existing.length === 1 && endpoints(existing[0]).length === 1) {
      selectThread(existing[0]);
    } else {
      const localDomain = ui("send-local-domain").value.trim();
      const localPeer = ui("send-local-peer").value.trim();
      if (!localDomain || !localPeer) {
        sendStatus.className = "error";
        sendStatus.textContent = "请先补全本机身份（连接设置）后再创建会话";
        target(d);
        openOptions("advanced");
        return;
      }
      try {
        const response = await fetch("/api/v1/conversations", {
          method: "POST", cache: "no-store",
          headers: { "Content-Type": "application/json", "X-Asend-Token": token },
          body: JSON.stringify({
            operation_id: newOperationId(),
            local_domain: localDomain, local_peer: localPeer,
            target_domain: d.domain_id, target_peer: d.peer_id, target_endpoint: d.endpoint_id,
          }),
        });
        const data = await response.json().catch(function () { return null; });
        if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
        const created = { conversation_id: data.conversation_id, kind: data.kind || "direct", participants: data.participants || [], messages: [], unread_count:0, message_count:0, last_created_ms: Date.now(), last_message:null };
        if (!threads.some(c => c.conversation_id === created.conversation_id)) threads.push(created);
        selectThread(created);
      } catch (error) {
        sendStatus.className = "error";
        sendStatus.textContent = "创建会话失败：" + (error && error.message ? error.message : "未知错误");
        target(d);
        openOptions("advanced");
        return;
      }
    }
    if (ui("send-target-endpoint").value !== d.endpoint_id) target(d);
    drawThread();
    openOptions("advanced");
  }
  function deviceButton(d) {
    const b = el("button","device-action","投送至 "+deviceName(d));
    b.addEventListener("click",()=>chooseDevice(d));
    return b;
  }
  function syncDevices(next) {
    devices = next.filter(d=>d.state === "Active" && !d.expired);
    ui("device-count").textContent = devices.length+" 个有效绑定 · 快速投送";
    ui("device-picker").replaceChildren();
    devices.forEach(d=>ui("device-picker").append(deviceButton(d)));
    if (!devices.length) ui("device-picker").append(el("p","meta","暂无有效绑定"));
    ui("targets").replaceChildren();
    devices.forEach(d => ui("targets").append(deviceButton(d)));
    if (!devices.length) ui("targets").append(el("p","meta","暂无有效绑定，请先连接与配对"));
    if (!active) target(null);
    if (active) {
      const list = endpoints(active);
      if (list.length !== 1 || ui("send-target-endpoint").value !== list[0].endpoint_id)
        target(list.length === 1 ? list[0] : null);
    }
    drawThread();
    applyQuickFilter();
  }
  function ready() {
    const list = active ? endpoints(active) : [];
    const valid = list.some(d=>d.endpoint_id === ui("send-target-endpoint").value &&
      d.peer_id === ui("send-target-peer").value && d.domain_id === ui("send-target-domain").value);
    if (!valid || !editor.value.trim() || ["send-addr","send-local-domain","send-local-peer"].some(id=>!ui(id).value.trim())) {
      sendStatus.textContent = !valid ? "请先选择有效的设备绑定" : !editor.value.trim() ? "请输入消息" : "请补全连接参数";
      if (editor.value.trim()) openOptions(valid ? "advanced" : "targets");
      return false;
    }
    return true;
  }
  click("choose-target",()=>openOptions("targets"));
  click("configure",()=>openOptions("advanced"));
  click("open-relay",()=>openOptions("relay-tools"));
  click("close-options",closeOptions);
  click("back-to-list",()=>ui("app").setAttribute("data-chat","list"));
  click("read-local",()=>markInboxRead(active));
  click("toggle-info",()=>ui("app").setAttribute("data-info",ui("thread-info").offsetWidth ? "closed" : "open"));
  click("add-device",()=>{showPage("devices"); quickConnect.click();});
  Object.entries({devices:"devices",files:"files",alerts:"notifications",profile:"profile"}).forEach(([key,page])=>click("open-"+key,()=>{showPage(page); if (page==="devices") deviceTab("devices");}));
  const deviceTabs = ["devices","connect","runtime","flows"];
  function deviceTab(key) {
    deviceTabs.forEach(k=>{
      ui("device-"+k).hidden = k !== key;
      ui("tab-"+k).setAttribute("aria-pressed",String(k===key));
    });
  }
  deviceTabs.forEach(k=>click("tab-"+k,()=>deviceTab(k)));
  deviceTab("devices");
  click("review-relay",()=>openOptions("relay-tools"));
  function selectDirectory(key) {
    ["devices","people","groups","bots","apps","nearby"].forEach(k=>ui("dir-"+k).setAttribute("aria-pressed",String(k===key)));
    var isNearby = key === "nearby";
    directoryEl.hidden = isNearby || key !== "devices";
    nearbyList.hidden = !isNearby;
    ui("dir-empty").hidden = isNearby || !directoryEl.hidden;
    ui("directory-title").textContent = ui("dir-"+key).textContent;
    ui("dir-empty").textContent = ui("directory-title").textContent+"数据尚未接入";
    if (isNearby) scanNearby();
  }
  async function scanNearby() {
    nearbyStatus.className = "";
    nearbyStatus.textContent = "扫描中…";
    nearbyList.replaceChildren();
    try {
      var response = await fetch("/api/v1/nearby/scan", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: "{}",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      var items = Array.isArray(data.items) ? data.items : [];
      if (!items.length) nearbyList.append(el("div", "empty", "未发现附近设备"));
      items.forEach(function (item) {
        var card = el("div", "notice-card");
        card.append(el("strong", "", item.alias || "未命名设备"));
        card.append(el("div", "meta", "地址 " + item.address));
        card.append(el("div", "meta", "实例 " + item.instance_id));
        card.append(el("div", "meta", "发现不自动信任 · 需配对或显式信任"));
        var fill = el("button", "", "填入文件发送地址");
        fill.type = "button";
        fill.addEventListener("click", function () {
          ui("file-send-addr").value = item.address;
          var split = item.address.lastIndexOf(":");
          if (split > 0) {
            var nextPort = Number(item.address.slice(split + 1)) + 1;
            if (Number.isFinite(nextPort) && nextPort > 0 && nextPort <= 65535) {
              ui("file-send-data-addr").value = item.address.slice(0, split + 1) + nextPort;
            }
          }
          ui("file-send-status").textContent = "已填入附近设备地址；仍需选择已信任会话";
        });
        card.append(fill);
        nearbyList.append(card);
      });
      nearbyStatus.textContent = "发现 " + items.length + " 台附近设备";
    } catch (error) {
      nearbyStatus.className = "error";
      nearbyStatus.textContent = "扫描失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  nearbyScan.addEventListener("click", scanNearby);
  ["devices","people","groups","bots","apps","nearby"].forEach(k=>click("dir-"+k,()=>selectDirectory(k)));
  selectDirectory("devices");
  drawThread();

  function renderInbox(data) {
    inboxUnreadCount = data.counts.unread_messages || 0;
    inboxEl.replaceChildren();
    inboxDraftsEl.replaceChildren();
    inboxStatus.className = "";
    inboxStatus.textContent = "会话 " + data.counts.conversations + " · 未读消息 " + data.counts.unread_messages;
    threads = data.conversations.slice().sort((a,b)=>b.last_created_ms-a.last_created_ms);
    const serverDrafts = Array.isArray(data.drafts) ? data.drafts : [];
    const serverDraftKeys = new Set(serverDrafts.map(draft => draft.conversation_id));
    serverDrafts.forEach(function (draft) {
      if (!draftDirty.has(draft.conversation_id)) drafts.set(draft.conversation_id, draft.text);
    });
    Array.from(drafts.keys()).forEach(function (key) {
      if (!serverDraftKeys.has(key) && !draftDirty.has(key) && key !== (active && active.conversation_id)) drafts.delete(key);
    });
    if (active && !draftDirty.has(active.conversation_id) && !editor.value) editor.value = drafts.get(active.conversation_id) || "";
    const current = threads.find(c=>c.conversation_id===threadKey());
    if (current) {
      active = current;
      syncDevices(devices);
    } else if (!active && threads.length && !editor.value && inboxFilter === "all") {
      selectThread(threads[0]);
      ui("app").setAttribute("data-chat","list");
    }
    applyQuickFilter();
    if (!data.drafts.length) {
      inboxDraftsEl.append(el("div", "empty", "暂无草稿"));
    }
    data.drafts.forEach(function (draft) {
      var card = el("div", "notice-card");
      card.append(el("strong", "", "草稿 " + draft.draft_id));
      card.append(el("p", "", draft.text));
      card.append(el("div", "meta", "会话 " + draft.conversation_id.slice(0, 10)));
      inboxDraftsEl.append(card);
    });
  }



  async function assistantPost(path, body, label) {
    assistantStatus.className = "";
    assistantStatus.textContent = label + "中…";
    try {
      var response = await fetch(path, {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify(body),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      await loadAssistant();
      return data;
    } catch (error) {
      assistantStatus.className = "error";
      assistantStatus.textContent = label + "失败：" + (error && error.message ? error.message : "未知错误");
      if (error && error.message === "SOURCE_CHANGED") {
        await loadAssistant();
        assistantStatus.className = "error";
        assistantStatus.textContent = label + "失败：SOURCE_CHANGED";
      }
      return null;
    }
  }

  async function generateAssistant() {
    var sources = document.getElementById("assistant-sources").value.split(",").map(function (item) {
      return item.trim();
    }).filter(function (item) { return item; });
    await assistantPost("/api/v1/assistant/drafts", {
      operation_id: newOperationId(),
      draft_id: document.getElementById("assistant-draft-id").value.trim(),
      kind: document.getElementById("assistant-kind").value,
      audience: document.getElementById("assistant-audience").value.trim(),
      source_notice_ids: sources,
    }, "生成草稿");
  }
  async function confirmAssistant(draftId) {
    await assistantPost("/api/v1/assistant/drafts/" + encodeURIComponent(draftId) + "/confirm", {
      operation_id: newOperationId(),
      confirmed: true,
    }, "确认草稿");
  }
  async function publishAssistant(draftId) {
    await assistantPost("/api/v1/assistant/drafts/" + encodeURIComponent(draftId) + "/publish-notice", {
      operation_id: newOperationId(),
      notice_id: document.getElementById("assistant-notice-id").value.trim(),
      base_version: Number(document.getElementById("assistant-base-version").value),
    }, "转公告");
  }
  async function discardAssistant(draftId) {
    await assistantPost("/api/v1/assistant/drafts/" + encodeURIComponent(draftId) + "/discard", {
      operation_id: newOperationId(),
    }, "清理草稿");
  }
  document.getElementById("assistant-generate").addEventListener("click", generateAssistant);


  function memberField(id) {
    return document.getElementById(id);
  }

  function fillMember(conversation, member, version) {
    memberField("member-conversation").value = conversation;
    memberField("member-domain").value = member.domain_id;
    memberField("member-peer").value = member.peer_id;
    memberField("member-base-version").value = version;
    memberField("member-permission").value = member.rule.permission || "inherit";
    memberField("member-scope").value = member.rule.scope || "all";
    memberField("member-expires").value = member.rule.expires_at_ms || "";
  }


  function runtimeField(id) {
    return document.getElementById(id);
  }



  function connectField(id) { return document.getElementById(id); }

  async function connectStart() {
    var mode = connectField("connect-mode").value;
    var address = connectField("connect-addr").value.trim();
    var body = {
      mode: mode,
      domain: connectField("connect-local-domain").value.trim(),
      peer: connectField("connect-local-peer").value.trim(),
    };
    if (mode === "listen") body.listen = address; else body.addr = address;
    connectSessionStatus.className = "";
    connectSessionStatus.textContent = "建立配对会话中…";
    try {
      var response = await fetch("/api/v1/connect/session/start", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify(body),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      connectSessionId = data.session_id;
      connectSessionData = data;
      connectResult.replaceChildren();
      var card = el("div", "notice-card");
      card.append(el("strong", "", "配对会话 " + data.session_id.slice(0, 10)));
      card.append(el("div", "meta", "核对码（两边应一致）：" + data.verification_code));
      card.append(el("div", "meta", "本机码：" + data.local_code));
      card.append(el("div", "meta", "对端码：" + data.remote_code_preview));
      card.append(el("div", "meta", "状态：请核对两边 6 位核对码一致后点击确认 · 未自动绑定"));
      connectResult.append(card);
      connectSessionStatus.textContent = "等待核对 6 位核对码";
    } catch (error) {
      connectSessionStatus.className = "error";
      connectSessionStatus.textContent = "建立配对失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  async function connectSessionAction(action, body, label) {
    if (!connectSessionId) {
      connectSessionStatus.className = "error";
      connectSessionStatus.textContent = "没有活动配对会话";
      return;
    }
    connectSessionStatus.className = "";
    connectSessionStatus.textContent = label + "中…";
    try {
      var response = await fetch("/api/v1/connect/session/" + encodeURIComponent(connectSessionId) + "/" + action, {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify(body),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      connectSessionStatus.textContent = label + "完成：" + data.state;
      connectSessionId = "";
      connectSessionData = null;
      connectResult.replaceChildren();
    } catch (error) {
      connectSessionStatus.className = "error";
      connectSessionStatus.textContent = label + "失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  document.getElementById("connect-start").addEventListener("click", connectStart);
  document.getElementById("connect-confirm").addEventListener("click", function () {
    var typed = connectField("connect-remote-code").value.trim();
    var remoteCode = typed || (connectSessionData && connectSessionData.remote_code_preview) || "";
    connectSessionAction("confirm", { remote_code: remoteCode }, "确认配对");
  });
  document.getElementById("connect-cancel").addEventListener("click", function () {
    connectSessionAction("cancel", {}, "取消配对");
  });




  async function loadRelaySettings() {
    try {
      var response = await fetch("/api/v1/relay/settings", {
        cache: "no-store", headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      relaySettingsRevision = data.revision;
      document.getElementById("relay-mode").value = data.settings.mode;
      document.getElementById("relay-authorized").value = data.settings.authorized_endpoints.join(",");
      document.getElementById("relay-expires").value = data.settings.expires_at_ms === null ? "" : data.settings.expires_at_ms;
      relaySettingsStatus.className = "";
      relaySettingsStatus.textContent = "修订 " + data.revision + " · 生效模式 " + data.effective_mode + " · 不监听剪贴板";
    } catch (error) {
      relaySettingsStatus.className = "error";
      relaySettingsStatus.textContent = "同步设置读取失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  async function saveRelaySettings() {
    var expiresRaw = document.getElementById("relay-expires").value.trim();
    var endpoints = document.getElementById("relay-authorized").value.split(",").map(function (item) { return item.trim(); }).filter(function (item) { return item; });
    relaySettingsStatus.className = "";
    relaySettingsStatus.textContent = "保存中…";
    try {
      var response = await fetch("/api/v1/relay/settings", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({
          base_revision: relaySettingsRevision,
          mode: document.getElementById("relay-mode").value,
          authorized_endpoints: endpoints,
          expires_at_ms: expiresRaw === "" ? null : Number(expiresRaw),
        }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      relaySettingsRevision = data.revision;
      await loadRelaySettings();
      relaySettingsStatus.textContent = "已保存修订 " + data.revision + " · 生效模式 " + data.effective_mode;
    } catch (error) {
      relaySettingsStatus.className = "error";
      relaySettingsStatus.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
      if (error && error.message === "VERSION_CONFLICT") await loadRelaySettings();
    }
  }

  async function clearRelay() {
    relaySettingsStatus.className = "";
    relaySettingsStatus.textContent = "清空中…";
    try {
      var response = await fetch("/api/v1/relay/clear", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: "{}",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      await loadRelay();
      relaySettingsStatus.textContent = "已清空本地记录 " + data.cleared + " 条；不撤销对端";
    } catch (error) {
      relaySettingsStatus.className = "error";
      relaySettingsStatus.textContent = "清空失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  document.getElementById("relay-settings-save").addEventListener("click", saveRelaySettings);
  document.getElementById("relay-clear").addEventListener("click", clearRelay);

  async function loadRelay() {
    relayList.replaceChildren();
    latestRelayCopy = null;
    try {
      var response = await fetch("/api/v1/relay", {
        cache: "no-store", headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      relayPendingCount = data.counts.incoming_pending || 0;
      if (!data.records.length) relayList.append(el("div", "empty", "暂无接力记录"));
      data.records.forEach(function (record) {
        var card = el("div", "notice-card");
        var top = el("div", "top");
        top.append(el("strong", "", (record.direction === "incoming" ? "来自对端" : "发往对端") + " · " + record.relay_kind));
        top.append(el("span", "state", record.state));
        card.append(top);
        card.append(el("p", "", record.text));
        card.append(el("div", "meta", "需显式处理：" + (record.requires_explicit_action ? "是" : "否") + " · 不自动执行/打开" + (record.failed_reason ? " · 失败原因 " + record.failed_reason : "") + (record.expired ? " · 已过期" : "")));
        if (record.requires_explicit_action) {
          var copyButton = el("button", "", "复制到剪贴板");
          copyButton.type = "button";
          copyButton.addEventListener("click", function () { relayAction(record, "copy"); });
          card.append(copyButton);
          if (latestRelayCopy === null) latestRelayCopy = copyButton;
          var ignoreButton = el("button", "", "忽略");
          ignoreButton.type = "button";
          ignoreButton.addEventListener("click", function () { relayAction(record, "ignore"); });
          card.append(ignoreButton);
        }
        relayList.append(card);
      });
    } catch (error) {
      relayStatus.className = "error";
      relayStatus.textContent = "接力读取失败：" + (error && error.message ? error.message : "未知错误");
    }
  }


  function focusLatestRelay() {
    openOptions("relay-tools");
    relayStatus.className = "";
    relayStatus.textContent = "定位最新待确认接力…";
    return loadRelay().then(function () {
      if (latestRelayCopy) {
        latestRelayCopy.focus();
        relayStatus.textContent = "已定位最新待确认接力：请核对后点击复制，不自动写入剪贴板/执行/打开";
        return true;
      }
      relayStatus.textContent = "暂无待确认接力";
      return false;
    });
  }

  function copyTextFallback(text) {
    return new Promise(function (resolve, reject) {
      if (typeof document.execCommand !== "function" || typeof document.createElement !== "function" || !document.body || typeof document.body.appendChild !== "function") {
        reject(new Error("CLIPBOARD_UNAVAILABLE"));
        return;
      }
      var area = document.createElement("textarea");
      var previous = document.activeElement;
      area.value = text;
      if (typeof area.setAttribute === "function") area.setAttribute("readonly", "");
      if (area.style) {
        area.style.position = "fixed";
        area.style.opacity = "0";
      }
      document.body.appendChild(area);
      if (typeof area.select === "function") area.select();
      var copied = false;
      try {
        copied = document.execCommand("copy") === true;
      } catch (_) {
        copied = false;
      }
      if (typeof area.remove === "function") area.remove();
      else if (typeof document.body.removeChild === "function") document.body.removeChild(area);
      if (previous && typeof previous.focus === "function") previous.focus();
      if (copied) resolve();
      else reject(new Error("CLIPBOARD_WRITE_FAILED"));
    });
  }

  async function writeClipboardText(text) {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      try {
        await navigator.clipboard.writeText(text);
        return;
      } catch (_) {
        throw new Error("CLIPBOARD_WRITE_FAILED");
      }
    }
    return copyTextFallback(text);
  }

  async function fetchCurrentRelayRecord(messageId) {
    var response = await fetch("/api/v1/relay", { cache: "no-store", headers: { "X-Asend-Token": token } });
    if (!response.ok) throw new Error("RELAY_REFRESH_FAILED");
    var data = await response.json().catch(function () { return null; });
    if (!data || !Array.isArray(data.records)) throw new Error("RELAY_REFRESH_FAILED");
    return data.records.find(function (item) { return item && item.message_id === messageId; }) || null;
  }

  async function relayAction(record, action) {
    relayStatus.className = "";
    relayStatus.textContent = (action === "copy" ? "确认复制" : "忽略") + "中…";
    try {
      if (action === "copy") {
        var current = await fetchCurrentRelayRecord(record.message_id);
        if (!current || current.expired || current.state !== "pending_confirmation" || !current.requires_explicit_action) {
          relayStatus.className = "error";
          relayStatus.textContent = current && current.expired
            ? "接力已过期：未写入剪贴板，也未标记为已复制"
            : "接力当前不可确认复制：未写入剪贴板";
          await loadRelay();
          return;
        }
        await writeClipboardText(current.text || record.text);
      }
      var response = await fetch("/api/v1/relay/" + encodeURIComponent(record.message_id) + "/" + action, {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: "{}",
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      relayStatus.textContent = "已" + (action === "copy" ? "确认复制" : "忽略") + "：" + data.state;
      await loadRelay();
    } catch (error) {
      relayStatus.className = "error";
      if (error && error.message === "CLIPBOARD_UNAVAILABLE") {
        relayStatus.textContent = "剪贴板不可用：未写入，也未标记为已复制";
      } else if (error && error.message === "CLIPBOARD_WRITE_FAILED") {
        relayStatus.textContent = "剪贴板写入失败：未标记为已复制";
      } else {
        relayStatus.textContent = "接力操作失败：" + (error && error.message ? error.message : "未知错误");
      }
    }
  }

  async function sendRelay() {
    if (!ready()) { relayStatus.textContent = sendStatus.textContent; return; }
    if (!window.confirm("确认接力至端点 " + ui("send-target-endpoint").value + "？共 " + editor.value.length + " 个字符")) return;
    relayStatus.className = "";
    relayStatus.textContent = "发送设备接力中…";
    try {
      var response = await fetch("/api/v1/relay/send", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({
          operation_id: newOperationId(),
          local_domain: document.getElementById("send-local-domain").value.trim(),
          local_peer: document.getElementById("send-local-peer").value.trim(),
          conversation_id: active ? active.conversation_id : "",
          addr: document.getElementById("send-addr").value.trim(),
          target_domain: document.getElementById("send-target-domain").value.trim(),
          target_peer: document.getElementById("send-target-peer").value.trim(),
          target_endpoint: document.getElementById("send-target-endpoint").value.trim(),
          delivery: Number(document.getElementById("send-delivery").value),
          relay_kind: document.getElementById("relay-kind").value,
          text: document.getElementById("send-text").value,
        }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      relayStatus.textContent = "已发送：" + data.record.state + " · 不自动执行/打开";
      await loadRelay();
    } catch (error) {
      relayStatus.className = "error";
      relayStatus.textContent = "发送接力失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  document.getElementById("relay-send").addEventListener("click", sendRelay);


  function parseGroupMembers() {
    var raw = document.getElementById("group-members").value.trim();
    if (!raw) {
      return [{
        domain: document.getElementById("send-target-domain").value.trim(),
        peer: document.getElementById("send-target-peer").value.trim(),
        endpoint: document.getElementById("send-target-endpoint").value.trim(),
        addr: document.getElementById("send-addr").value.trim(),
        key: document.getElementById("group-member-key").value.trim(),
      }];
    }
    return raw.split(/\n/).map(function (line) { return line.trim(); }).filter(function (line) { return line; }).map(function (line) {
      var parts = line.split(/[\s,]+/).filter(function (part) { return part; });
      if (parts.length !== 5) throw new Error("INVALID_GROUP_MEMBER_LINE");
      return { domain: parts[0], peer: parts[1], endpoint: parts[2], addr: parts[3], key: parts[4] };
    });
  }

  async function sendGroup() {
    groupStatus.className = "";
    groupStatus.textContent = "群发中…";
    try {
      var members = parseGroupMembers();
      var response = await fetch("/api/v1/group/send", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({
          operation_id: newOperationId(),
          local_domain: document.getElementById("send-local-domain").value.trim(),
          local_peer: document.getElementById("send-local-peer").value.trim(),
          conversation_id: document.getElementById("group-conversation-id").value.trim(),
          members: members,
          text: document.getElementById("send-text").value,
        }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      groupStatus.textContent = "群发结果：已投递 " + data.delivered + " · 离线 " + data.offline + " · 失败 " + data.failed;
    } catch (error) {
      groupStatus.className = "error";
      groupStatus.textContent = "群发失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  document.getElementById("send-group-button").addEventListener("click", sendGroup);

  let sending = false;
  async function sendMessage() {
    if (sending || !ready()) return;
    const key = threadKey(), text = editor.value;
    sending = true;
    sendStatus.className = "";
    sendStatus.textContent = "发送中…";
    try {
      var response = await fetch("/api/v1/messages/send", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({
          operation_id: newOperationId(),
          local_domain: document.getElementById("send-local-domain").value.trim(),
          local_peer: document.getElementById("send-local-peer").value.trim(),
          conversation_id: active ? active.conversation_id : "",
          addr: document.getElementById("send-addr").value.trim(),
          target_domain: document.getElementById("send-target-domain").value.trim(),
          target_peer: document.getElementById("send-target-peer").value.trim(),
          target_endpoint: document.getElementById("send-target-endpoint").value.trim(),
          delivery: Number(document.getElementById("send-delivery").value),
          text: document.getElementById("send-text").value,
        }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      if (drafts.get(key) === text) {
        drafts.delete(key);
        draftDirty.delete(key);
      }
      await flushDraft(key);
      if (key !== threadKey()) return;
      sendStatus.textContent = "状态 " + data.state + " · 结果 " + (data.result === null ? "无回执" : data.result) + " · 消息 " + data.message_id.slice(0, 12);
      if (editor.value === text) editor.value = "";
      await loadInbox();
      const sent = threads.find(c=>c.conversation_id === data.conversation_id);
      if (key === threadKey() && !editor.value && sent && endpoints(sent).length === 1 &&
          endpoints(sent)[0].endpoint_id === data.endpoint_id) {
        active = sent;
        drawThread();
        applyQuickFilter();
      }
    } catch (error) {
      if (key !== threadKey()) return;
      sendStatus.className = "error";
      sendStatus.textContent = "发送失败：" + (error && error.message ? error.message : "未知错误");
    } finally { sending = false; }
  }
  if (loadOlderButton) loadOlderButton.addEventListener("click", loadOlderMessages);
  document.getElementById("send-button").addEventListener("click", sendMessage);
  document.getElementById("send-text").addEventListener("input", function () {
    if (active) rememberDraft(active.conversation_id, document.getElementById("send-text").value);
  });
  document.getElementById("send-text").addEventListener("keydown", function (event) {
    if (!event.isComposing && event.key === "Enter" && !event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey) {
      event.preventDefault();
      sendMessage();
    }
  });

  async function connectPost(path, body, label) {
    connectStatus.className = "";
    connectStatus.textContent = label + "中…";
    connectResult.replaceChildren();
    try {
      var response = await fetch(path, {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify(body),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      var card = el("div", "notice-card");
      card.append(el("strong", "", label + "通过"));
      card.append(el("div", "meta", "配对码 " + data.code));
      card.append(el("div", "meta", "域 " + data.domain_id + " · Peer " + data.peer_id));
      card.append(el("div", "meta", "端点 " + data.endpoint_id));
      card.append(el("div", "meta", "仅预览 · 未建立网络会话/未自动确认"));
      connectResult.append(card);
      connectStatus.textContent = label + "完成";
    } catch (error) {
      connectStatus.className = "error";
      connectStatus.textContent = label + "失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  document.getElementById("connect-preview").addEventListener("click", function () {
    connectPost("/api/v1/connect/preview", { code: document.getElementById("connect-code").value.trim() }, "配对码预览");
  });
  document.getElementById("connect-invite").addEventListener("click", function () {
    connectPost("/api/v1/connect/invite", {
      domain: document.getElementById("connect-domain").value.trim(),
      peer: document.getElementById("connect-peer").value.trim(),
    }, "邀请码生成");
  });

  async function loadRuntime() {
    runtimeInfoEl.replaceChildren();
    try {
      var response = await fetch("/api/v1/runtime", {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      var card = el("div", "notice-card");
      var top = el("div", "top");
      top.append(el("strong", "", "运行状态"));
      top.append(el("span", "state", data.state));
      card.append(top);
      card.append(el("div", "meta", "监听 " + (data.listen_addr || "未启动") + " · 端点 " + (data.endpoint_id || "未知")));
      card.append(el("div", "meta", "身份文件 " + (data.identity_present ? "存在" : "未生成") + " · 信任 " + data.bindings.trusted + " · 撤销 " + data.bindings.revoked));
      if (data.last_error) card.append(el("div", "meta", "最近错误：" + data.last_error));
      if (data.running && data.domain_id && data.peer_id) {
        ui("send-local-domain").value = data.domain_id;
        ui("send-local-peer").value = data.peer_id;
      }
      runtimeInfoEl.append(card);
      runtimeMessage.className = "";
      runtimeMessage.textContent = "运行时" + data.state;
    } catch (error) {
      runtimeMessage.className = "error";
      runtimeMessage.textContent = "运行时读取失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  async function runtimePost(action, body, label) {
    runtimeMessage.className = "";
    runtimeMessage.textContent = label + "中…";
    try {
      var response = await fetch("/api/v1/runtime/" + action, {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify(body),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      await loadRuntime();
      return data;
    } catch (error) {
      runtimeMessage.className = "error";
      runtimeMessage.textContent = label + "失败：" + (error && error.message ? error.message : "未知错误");
      return null;
    }
  }

  runtimeField("runtime-start").addEventListener("click", async function () {
    var startBody = {
      listen: runtimeField("runtime-listen").value.trim(),
      domain: runtimeField("runtime-domain").value.trim(),
      peer: runtimeField("runtime-peer").value.trim(),
    };
    var discoverListen = runtimeField("runtime-discover").value.trim();
    if (discoverListen) startBody.discover_listen = discoverListen;
    await runtimePost("start", startBody, "启动运行时");
  });
  runtimeField("runtime-stop").addEventListener("click", async function () {
    await runtimePost("stop", {}, "停止运行时");
  });
  runtimeField("runtime-trust").addEventListener("click", async function () {
    await runtimePost("trust", {
      domain: runtimeField("runtime-trust-domain").value.trim(),
      peer: runtimeField("runtime-trust-peer").value.trim(),
      endpoint: runtimeField("runtime-trust-endpoint").value.trim(),
    }, "信任设备");
  });
  runtimeField("runtime-revoke").addEventListener("click", async function () {
    await runtimePost("revoke", {
      endpoint: runtimeField("runtime-revoke-endpoint").value.trim(),
    }, "撤销设备");
  });

  async function loadMembers() {
    membersEl.replaceChildren();
    try {
      var response = await fetch("/api/v1/members", {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      if (!data.groups.length) {
        membersEl.append(el("div", "empty", "暂无群组"));
      }
      data.groups.forEach(function (group) {
        var card = el("div", "notice-card");
        var top = el("div", "top");
        top.append(el("strong", "", "群 " + group.conversation_id.slice(0, 10)));
        top.append(el("span", "state", "版本 " + group.version));
        card.append(top);
        group.members.forEach(function (member) {
          var meta = el("div", "meta", "成员 " + member.domain_id.slice(0, 8) + " / " + member.peer_id.slice(0, 8) + " · 生效 " + member.effective.effective + " (" + member.effective.reason + ") · 规则 " + member.rule.permission + "/" + member.rule.scope);
          card.append(meta);
          var choose = el("button", "", "选择设置");
          choose.type = "button";
          choose.addEventListener("click", function () {
            fillMember(group.conversation_id, member, group.version);
          });
          card.append(choose);
        });
        membersEl.append(card);
      });
      memberStatus.className = "";
      memberStatus.textContent = "群组 " + data.groups.length;
    } catch (error) {
      memberStatus.className = "error";
      memberStatus.textContent = "成员权限读取失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  async function saveMember() {
    var expiresRaw = memberField("member-expires").value.trim();
    var body = {
      operation_id: newOperationId(),
      conversation_id: memberField("member-conversation").value.trim(),
      member_domain: memberField("member-domain").value.trim(),
      member_peer: memberField("member-peer").value.trim(),
      base_version: Number(memberField("member-base-version").value),
      permission: memberField("member-permission").value,
      scope: memberField("member-scope").value,
      expires_at_ms: expiresRaw === "" ? null : Number(expiresRaw),
    };
    memberStatus.className = "";
    memberStatus.textContent = "保存中…";
    try {
      var response = await fetch("/api/v1/members", {
        method: "PUT",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify(body),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      memberField("member-base-version").value = data.version;
      await loadMembers();
      memberStatus.textContent = "已保存权限，版本 " + data.version;
    } catch (error) {
      memberStatus.className = "error";
      memberStatus.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
      if (error && error.message === "VERSION_CONFLICT") await loadMembers();
    }
  }
  memberField("member-save").addEventListener("click", saveMember);

  async function loadAssistant() {
    assistantEl.replaceChildren();
    try {
      var response = await fetch("/api/v1/assistant", {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      if (!data.drafts.length) {
        assistantEl.append(el("div", "empty", "暂无助手草稿"));
      }
      data.drafts.forEach(function (draft) {
        var card = el("div", "notice-card");
        var top = el("div", "top");
        top.append(el("strong", "", "草稿 " + draft.draft_id + " · " + draft.kind));
        top.append(el("span", "state", draft.status));
        card.append(top);
        card.append(el("div", "meta", "受众 " + draft.audience));
        draft.claims.forEach(function (claim) {
          card.append(el("p", "", claim.text));
          claim.citations.forEach(function (citation) {
            card.append(el("div", "meta", "引用 " + citation.source_notice_id + " 第 " + citation.version + " 版 · " + citation.locator));
          });
        });
        if (draft.status === "draft") {
          var confirm = el("button", "", "确认草稿");
          confirm.type = "button";
          confirm.addEventListener("click", function () { confirmAssistant(draft.draft_id); });
          card.append(confirm);
        } else {
          var publish = el("button", "", "转为公告");
          publish.type = "button";
          publish.addEventListener("click", function () { publishAssistant(draft.draft_id); });
          card.append(publish);
        }
        var discard = el("button", "", "清理草稿");
        discard.type = "button";
        discard.addEventListener("click", function () { discardAssistant(draft.draft_id); });
        card.append(discard);
        assistantEl.append(card);
      });
      if (data.hidden_drafts > 0) {
        assistantEl.append(el("div", "meta", "有 " + data.hidden_drafts + " 条草稿因引用来源失效已隐藏"));
      }
      assistantEl.append(el("div", "meta", "提供方：" + data.provider_state));
      assistantStatus.className = "";
      assistantStatus.textContent = "可见草稿 " + data.drafts.length + " · 隐藏 " + data.hidden_drafts;
    } catch (error) {
      assistantEl.append(el("div", "meta", "助手草稿读取失败：" + (error && error.message ? error.message : "未知错误")));
    }
  }

  async function loadInbox() {
    const seq = ++inboxRequest;
    try {
      var response = await fetch("/api/v1/inbox?filter=" + encodeURIComponent(inboxFilter), {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (seq !== inboxRequest) return;
      if (!response.ok && missingStore(data)) {
        threads = [];
        applyQuickFilter();
        inboxDraftsEl.replaceChildren();
        inboxStatus.className = "";
        inboxStatus.textContent = "尚未找到消息库 · 请确认数据目录";
        return;
      }
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      renderInbox(data);
    } catch (error) {
      if (seq !== inboxRequest) return;
      inboxStatus.className = "error";
      inboxStatus.textContent = "收件箱读取失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  async function markInboxRead(conversation) {
    var ids = conversation.messages.filter(function (message) {
      return message.unread;
    }).map(function (message) {
      return message.message_id;
    });
    if (!ids.length) return;
    inboxStatus.className = "";
    inboxStatus.textContent = "标记中…";
    try {
      var response = await fetch("/api/v1/inbox/read", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({
          operation_id: newOperationId(),
          conversation_id: conversation.conversation_id,
          message_ids: ids,
        }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      await loadInbox();
    } catch (error) {
      inboxStatus.className = "error";
      inboxStatus.textContent = "标记失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  ["all","unread","devices"].forEach(key=>click("inbox-"+key,()=>{
    inboxFilter = key;
    ["all","unread","devices"].forEach(k=>ui("inbox-"+k).className=k===key ? "active" : "");
    loadInbox();
  }));

  function fileSendTarget() {
    if (!active) return null;
    const profiles = active.detail && Array.isArray(active.detail.participants) ? active.detail.participants : [];
    for (const profile of profiles) {
      const endpoints = Array.isArray(profile.endpoints) ? profile.endpoints : [];
      const endpoint = endpoints.find(item => item.state === "Active" && !item.expired);
      if (!endpoint) continue;
      const local = profiles.find(item => item.domain_id !== profile.domain_id || item.peer_id !== profile.peer_id) || {
        domain_id: ui("send-local-domain").value.trim(),
        peer_id: ui("send-local-peer").value.trim(),
      };
      if (!local.domain_id || !local.peer_id) continue;
      return {
        localDomain: local.domain_id,
        localPeer: local.peer_id,
        targetDomain: profile.domain_id,
        targetPeer: profile.peer_id,
        targetEndpoint: endpoint.endpoint_id,
      };
    }
    return null;
  }

  async function sendFile() {
    const status = ui("file-send-status");
    const target = fileSendTarget();
    const path = ui("file-send-path").value.trim();
    const addr = ui("file-send-addr").value.trim();
    const dataAddr = ui("file-send-data-addr").value.trim();
    if (!active || !target || !path || !addr || !dataAddr) {
      status.className = "error";
      status.textContent = "请选择会话并填写本机路径、控制地址、数据地址";
      return;
    }
    status.className = "";
    status.textContent = "发送中…";
    try {
      var response = await fetch("/api/v1/files/send", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({
          operation_id: newOperationId(),
          local_domain: target.localDomain,
          local_peer: target.localPeer,
          conversation_id: active.conversation_id,
          addr: addr,
          data_addr: dataAddr,
          target_domain: target.targetDomain,
          target_peer: target.targetPeer,
          target_endpoint: target.targetEndpoint,
          path: path,
        }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      status.textContent = "已保存 " + data.transfer_id.slice(0, 12) + " · 摘要 " + data.final_digest.slice(0, 12);
      await loadFiles();
    } catch (error) {
      status.className = "error";
      status.textContent = "发送失败：" + (error && error.message ? error.message : "未知错误");
    }
  }
  click("file-send-button", sendFile);
  async function loadFileEvents() {
    if (!filesEventsEl) return;
    filesEventsEl.replaceChildren();
    try {
      var response = await fetch("/api/v1/files/events", { cache: "no-store", headers: { "X-Asend-Token": token } });
      if (!response.ok) return;
      var data = await response.json();
      var events = Array.isArray(data.events) ? data.events : [];
      if (!events.length) {
        filesEventsEl.append(el("div", "empty", "暂无文件事件"));
        return;
      }
      events.forEach(function (event) {
        var directionLabel = event.direction === "outgoing" ? "发出" : event.direction === "incoming" ? "接收" : "方向未知";
        filesEventsEl.append(el("div", "meta", new Date(event.at_ms).toLocaleString() + " · " + directionLabel + " · " + event.state + " · " + event.transfer_id.slice(0, 10)));
      });
    } catch (error) {
      filesEventsEl.append(el("div", "meta", "文件事件读取失败"));
    }
  }

  async function fileAction(action, transferId, label) {
    filesMessage.className = "";
    filesMessage.textContent = label + "中…";
    try {
      var response = await fetch("/api/v1/files/" + action, {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({ operation_id: newOperationId(), transfer_id: transferId }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      await loadFiles();
      filesMessage.textContent = label + "成功：" + data.state + "（epoch " + data.epoch + "）";
    } catch (error) {
      filesMessage.className = "error";
      filesMessage.textContent = label + "失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  async function bindFileConversation(transferId, conversationId) {
    filesMessage.className = "";
    filesMessage.textContent = conversationId ? "绑定会话中…" : "解绑会话中…";
    try {
      var response = await fetch("/api/v1/files/conversation", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({ transfer_id: transferId, conversation_id: conversationId }),
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      await loadFiles();
      filesMessage.textContent = conversationId ? "已绑定当前会话" : "已解绑会话";
    } catch (error) {
      filesMessage.className = "error";
      filesMessage.textContent = "会话绑定失败：" + (error && error.message ? error.message : "未知错误");
    }
  }

  async function loadFiles() {
    filesEl.replaceChildren();
    try {
      var response = await fetch("/api/v1/files", {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      if (!data.items.length) {
        filesEl.append(el("div", "empty", "暂无文件任务"));
      }
      data.items.forEach(function (item) {
        var card = el("div", "notice-card");
        var top = el("div", "top");
        top.append(el("strong", "", "传输 " + item.transfer_id.slice(0, 12)));
        top.append(el("span", "state", item.state));
        card.append(top);
        var directionLabel = item.direction === "outgoing" ? "发出" : item.direction === "incoming" ? "接收" : "方向未知";
        card.append(el("div", "meta", directionLabel + " · 文件 " + item.file_count + " 个 · " + item.total_bytes + " 字节 · " + (item.conversation_id ? "会话 " + item.conversation_id.slice(0, 10) : "未绑定会话")));
        card.append(el("div", "meta", "检查点 " + (item.checkpoint_present ? "有" : "无") + " · 最终摘要 " + (item.final_digest_present ? "有" : "无") + " · 保存证据 " + (item.saved_evidence ? "有" : "无")));
        if (["ARMED", "WRITING", "CHECK", "RECOVER", "READY"].indexOf(item.state) >= 0) {
          var pauseButton = el("button", "", "暂停");
          pauseButton.type = "button";
          pauseButton.addEventListener("click", function () { fileAction("pause", item.transfer_id, "暂停"); });
          card.append(pauseButton);
        }
        if (active && item.conversation_id !== active.conversation_id) {
          var bindButton = el("button", "", "绑定当前会话");
          bindButton.type = "button";
          bindButton.addEventListener("click", function () { bindFileConversation(item.transfer_id, active.conversation_id); });
          card.append(bindButton);
        }
        if (item.conversation_id) {
          var unbindButton = el("button", "", "解绑会话");
          unbindButton.type = "button";
          unbindButton.addEventListener("click", function () { bindFileConversation(item.transfer_id, null); });
          card.append(unbindButton);
        }
        if (item.state === "PAUSED") {
          var resumeButton = el("button", "", "继续");
          resumeButton.type = "button";
          resumeButton.addEventListener("click", function () { fileAction("resume", item.transfer_id, "继续"); });
          card.append(resumeButton);
        }
        filesEl.append(card);
      });
      await loadFileEvents();
    } catch (error) {
      filesEl.append(el("div", "meta", "文件任务读取失败：" + (error && error.message ? error.message : "未知错误")));
    }
  }



  async function loadFlows() {
    flowsEl.replaceChildren();
    try {
      var response = await fetch("/api/v1/flows", {
        cache: "no-store", headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      Object.keys(data.flows).forEach(function (name) {
        var flow = data.flows[name];
        var card = el("div", "notice-card");
        var top = el("div", "top");
        top.append(el("strong", "", name));
        top.append(el("span", "state", flow.dual_machine_verified ? "双机已验证" : "未双机验证"));
        card.append(top);
        card.append(el("div", "meta", "本地 " + (flow.local_verified ? "已验证" : "未验证") + " · 回环 " + (flow.loopback_verified ? "已验证" : "未验证")));
        card.append(el("div", "meta", "缺条件：" + flow.missing.join("、")));
        flowsEl.append(card);
      });
    } catch (error) {
      flowsEl.append(el("div", "meta", "流程状态读取失败：" + (error && error.message ? error.message : "未知错误")));
    }
  }

  async function loadDevices() {
    devicesEl.replaceChildren();
    try {
      var response = await fetch("/api/v1/devices", {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      [
        ["设备接力", data.relay],
        ["同步设置", data.sync],
      ].forEach(function (entry) {
        var card = el("div", "notice-card");
        card.append(el("strong", "", entry[0]));
        card.append(el("div", "meta", "状态：" + entry[1].state + " · " + entry[1].reason_code));
        card.append(el("div", "meta", "缺条件：" + entry[1].missing.join("、")));
        card.append(el("div", "meta", "不会自动复制剪贴板或执行命令"));
        devicesEl.append(card);
      });
    } catch (error) {
      devicesEl.append(el("div", "meta", "设备接力读取失败：" + (error && error.message ? error.message : "未知错误")));
    }
  }

  async function loadDirectory() {
    const seq = ++directoryRequest;
    directoryEl.replaceChildren();
    try {
      var response = await fetch("/api/v1/directory", {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      if (seq !== directoryRequest) return;
      syncDevices(data.devices);
      if (!data.devices.length) {
        directoryEl.append(el("div", "empty", "暂无已验证设备绑定"));
      }
      data.devices.forEach(function (device) {
        var card = el("div", "notice-card");
        var top = el("div", "top");
        top.append(el("strong", "", device.name === null ? "未命名设备" : device.name));
        top.append(el("span", "state", device.state));
        card.append(top);
        card.append(el("div", "meta", "端点 " + device.endpoint_id));
        card.append(el("div", "meta", "主体 " + device.domain_id + " / " + device.peer_id));
        card.append(el("div", "meta", "名称未验证 · 无在线状态/能力声明"));
        if (devices.includes(device)) card.append(deviceButton(device));
        directoryEl.append(card);
      });
      if (data.revoked_endpoints.length) {
        var revoked = el("div", "notice-card");
        revoked.append(el("strong", "", "已撤销端点"));
        revoked.append(el("div", "meta", data.revoked_endpoints.join("、")));
        directoryEl.append(revoked);
      }
      var unavailable = Object.keys(data.sections).filter(function (key) {
        return data.sections[key].state === "unavailable";
      });
      if (unavailable.length) {
        directoryEl.append(el("div", "meta", "未接入分区：" + unavailable.join("、")));
      }
    } catch (error) {
      if (seq !== directoryRequest) return;
      syncDevices([]);
      directoryEl.append(el("div", "meta", "通讯录读取失败：" + (error && error.message ? error.message : "未知错误")));
    }
  }

  async function loadProjections() {
    projectionsEl.replaceChildren();
    var panels = [
      ["群组托管", "/api/v1/hosting", "不会自动接管，需先具备设备许可与群委派。"],
      ["治理恢复", "/api/v1/recovery", "普通成员不显示运维拓扑；当前无副本与文件源健康证据。"],
    ];
    for (var index = 0; index < panels.length; index++) {
      var title = panels[index][0];
      var endpoint = panels[index][1];
      var hint = panels[index][2];
      var card = el("div", "notice-card");
      card.append(el("strong", "", title));
      try {
        var response = await fetch(endpoint, {
          cache: "no-store",
          headers: { "X-Asend-Token": token },
        });
        var data = await response.json().catch(function () { return null; });
        if (!response.ok) {
          throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
        }
        card.append(el("div", "meta", "状态：" + data.state + " · " + data.reason_code));
        var missing = el("div", "meta", "缺条件：" + data.missing.join("、"));
        card.append(missing);
        card.append(el("p", "", hint));
      } catch (error) {
        card.append(el("div", "meta", "读取失败：" + (error && error.message ? error.message : "未知错误")));
      }
      projectionsEl.append(card);
    }
  }

  document.getElementById("publish-notice").addEventListener("click", publishNotice);
  click("notice-use-conversation", useCurrentNoticeConversation);


  quickFilter.addEventListener("input", applyQuickFilter);
  document.addEventListener("keydown", function (event) {
    var key = event.key ? event.key.toLowerCase() : "";
    if ((event.ctrlKey || event.metaKey) && key === "k") {
      event.preventDefault();
      showPage("messages");
      ui("app").setAttribute("data-chat","list");
      quickFilter.focus();
      quickFilter.select();
    } else if (event.altKey && (event.ctrlKey || event.metaKey) && key === "s") {
      event.preventDefault();
      showPage("messages");
      revealThread();
      var sendText = document.getElementById("send-text");
      sendText.focus();
      sendText.select();
      sendStatus.className = "";
      sendStatus.textContent = "已聚焦发送正文，确认目标与投递等级后按 Enter 发送";
    } else if (event.altKey && (event.ctrlKey || event.metaKey) && key === "v") {
      event.preventDefault();
      focusLatestRelay();
    } else if (key === "escape" && !ui("options").hidden) {
      closeOptions();
    } else if (key === "escape" && document.activeElement === quickFilter) {
      quickFilter.value = "";
      applyQuickFilter();
      quickFilter.blur();
    }
  });

  refresh.addEventListener("click", function () {
    load();
    loadPreferences();
    loadNotices();
    loadRelay();
    loadRelaySettings();
    loadRuntime();
    loadMembers();
    loadAssistant();
    loadInbox();
    loadFiles();
    loadDevices();
    loadFlows();
    loadDirectory();
    loadProjections();
  });
  load();
  loadPreferences();
  loadNotices();
  loadRelay();
  loadRelaySettings();
  loadRuntime();
  loadMembers();
  loadAssistant();
  loadInbox();
  loadFiles();
  loadDevices();
  loadFlows();
  loadDirectory();
  loadProjections();
})();
