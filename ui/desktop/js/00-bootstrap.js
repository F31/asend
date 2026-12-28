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
    notifications: ["通知中心", "待处理事项、公告确认与文件事件"],
    settings: ["设置", "通知与声音、同步与平台适配"],
    profile: ["我的", "个人空间与真实能力入口"]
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
      if (id === "nav-devices") { showDevices("nav"); return; }
      if (id === "nav-settings") { openPreferencesDialog("root", button); return; }
      showPage(navMap[id]);
      if (id === "nav-messages") ui("app").setAttribute("data-chat","list");
      if (id === "nav-directory") loadDirectory();
      if (id === "nav-notifications") renderNotificationEvents();
    });
  });
  var quickSend = document.getElementById("devices-quick-send");
  if (quickSend) quickSend.addEventListener("click", function () { openQuickSend(); });
  var quickConnect = document.getElementById("devices-quick-connect");
  if (quickConnect) quickConnect.addEventListener("click", function () {
    openManualPairing();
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

