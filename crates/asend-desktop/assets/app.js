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

  function el(tag, cls, text) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  var DIALOG_ICONS = {
    ScanLine: [["path",{d:"M3 7V5a2 2 0 0 1 2-2h2"}],["path",{d:"M17 3h2a2 2 0 0 1 2 2v2"}],["path",{d:"M21 17v2a2 2 0 0 1-2 2h-2"}],["path",{d:"M7 21H5a2 2 0 0 1-2-2v-2"}],["path",{d:"M7 12h10"}]],
    MonitorSmartphone: [["path",{d:"M18 8V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h8"}],["path",{d:"M10 19v-3.96 3.15"}],["path",{d:"M7 19h5"}],["rect",{width:"6",height:"10",x:"16",y:"12",rx:"2"}]],
    UserRoundPlus: [["path",{d:"M2 21a8 8 0 0 1 13.292-6"}],["circle",{cx:"10",cy:"8",r:"5"}],["path",{d:"M19 16v6"}],["path",{d:"M22 19h-6"}]],
    Monitor: [["rect",{width:"20",height:"14",x:"2",y:"3",rx:"2"}],["line",{x1:"8",x2:"16",y1:"21",y2:"21"}],["line",{x1:"12",x2:"12",y1:"17",y2:"21"}]],
    Users: [["path",{d:"M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"}],["path",{d:"M16 3.128a4 4 0 0 1 0 7.744"}],["path",{d:"M22 21v-2a4 4 0 0 0-3-3.87"}],["circle",{cx:"9",cy:"7",r:"4"}]],
    Radio: [["path",{d:"M16.247 7.761a6 6 0 0 1 0 8.478"}],["path",{d:"M19.075 4.933a10 10 0 0 1 0 14.134"}],["path",{d:"M4.925 19.067a10 10 0 0 1 0-14.134"}],["path",{d:"M7.753 16.239a6 6 0 0 1 0-8.478"}],["circle",{cx:"12",cy:"12",r:"2"}]],
    Hash: [["line",{x1:"4",x2:"20",y1:"9",y2:"9"}],["line",{x1:"4",x2:"20",y1:"15",y2:"15"}],["line",{x1:"10",x2:"8",y1:"3",y2:"21"}],["line",{x1:"16",x2:"14",y1:"3",y2:"21"}]],
    Send: [["path",{d:"M14.536 21.686a.5.5 0 0 0 .937-.024l6.5-19a.496.496 0 0 0-.635-.635l-19 6.5a.5.5 0 0 0-.024.937l7.93 3.18a2 2 0 0 1 1.112 1.11z"}],["path",{d:"m21.854 2.147-10.94 10.939"}]],
    Bot: [["path",{d:"M12 8V4H8"}],["rect",{width:"16",height:"12",x:"4",y:"8",rx:"2"}],["path",{d:"M2 14h2"}],["path",{d:"M20 14h2"}],["path",{d:"M15 13v2"}],["path",{d:"M9 13v2"}]],
    Mountain: [["path",{d:"m8 3 4 8 5-5 5 15H2L8 3z"}]],
    UserRound: [["circle",{cx:"12",cy:"8",r:"5"}],["path",{d:"M20 21a8 8 0 0 0-16 0"}]],
    FileText: [["path",{d:"M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"}],["path",{d:"M14 2v5a1 1 0 0 0 1 1h5"}],["path",{d:"M10 9H8"}],["path",{d:"M16 13H8"}],["path",{d:"M16 17H8"}]],
    FileImage: [["path",{d:"M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"}],["path",{d:"M14 2v5a1 1 0 0 0 1 1h5"}],["circle",{cx:"10",cy:"12",r:"2"}],["path",{d:"m20 17-1.296-1.296a2.41 2.41 0 0 0-3.408 0L9 22"}]],
    Image: [["rect",{width:"18",height:"18",x:"3",y:"3",rx:"2",ry:"2"}],["circle",{cx:"9",cy:"9",r:"2"}],["path",{d:"m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"}]],
    Copy: [["rect",{width:"14",height:"14",x:"8",y:"8",rx:"2",ry:"2"}],["path",{d:"M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"}]],
    Ellipsis: [["circle",{cx:"12",cy:"12",r:"1"}],["circle",{cx:"19",cy:"12",r:"1"}],["circle",{cx:"5",cy:"12",r:"1"}]],
    Paperclip: [["path",{d:"m16 6-8.414 8.586a2 2 0 0 0 2.829 2.829l8.414-8.586a4 4 0 1 0-5.657-5.657l-8.379 8.551a6 6 0 1 0 8.485 8.485l8.379-8.551"}]],
    CheckCheck: [["path",{d:"M18 6 7 17l-5-5"}],["path",{d:"m22 10-7.5 7.5L13 16"}]],
    BellOff: [["path",{d:"M10.268 21a2 2 0 0 0 3.464 0"}],["path",{d:"M17 17H4a1 1 0 0 1-.74-1.673C4.59 13.956 6 12.499 6 8a6 6 0 0 1 .258-1.742"}],["path",{d:"m2 2 20 20"}],["path",{d:"M8.668 3.01A6 6 0 0 1 18 8c0 2.687.77 4.653 1.707 6.05"}]],
    Pin: [["path",{d:"M12 17v5"}],["path",{d:"M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"}]],
    Settings: [["path",{d:"M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"}],["circle",{cx:"12",cy:"12",r:"3"}]],
    MessageCircle: [["path",{d:"M2.992 16.342a2 2 0 0 1 .094 1.167l-1.065 3.29a1 1 0 0 0 1.236 1.168l3.413-.998a2 2 0 0 1 1.099.092 10 10 0 1 0-4.777-4.719"}]],
    Sparkles: [["path",{d:"M11.017 2.814a1 1 0 0 1 1.966 0l1.051 5.558a2 2 0 0 0 1.594 1.594l5.558 1.051a1 1 0 0 1 0 1.966l-5.558 1.051a2 2 0 0 0-1.594 1.594l-1.051 5.558a1 1 0 0 1-1.966 0l-1.051-5.558a2 2 0 0 0-1.594-1.594l-5.558-1.051a1 1 0 0 1 0-1.966l5.558-1.051a2 2 0 0 1 1.594-1.594z"}],["path",{d:"M20 2v4"}],["path",{d:"M22 4h-4"}],["circle",{cx:"4",cy:"20",r:"2"}]],
    Trash2: [["path",{d:"M10 11v6"}],["path",{d:"M14 11v6"}],["path",{d:"M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"}],["path",{d:"M3 6h18"}],["path",{d:"M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"}]],
    ChevronRight: [["path",{d:"m9 18 6-6-6-6"}]],
    Megaphone: [["path",{d:"M11 6a13 13 0 0 0 8.4-2.8A1 1 0 0 1 21 4v12a1 1 0 0 1-1.6.8A13 13 0 0 0 11 14H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z"}],["path",{d:"M6 14a12 12 0 0 0 2.4 7.2 2 2 0 0 0 3.2-2.4A8 8 0 0 1 10 14"}],["path",{d:"M8 6v8"}]],
    ShieldCheck: [["path",{d:"M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"}],["path",{d:"m9 12 2 2 4-4"}]],
    MonitorCheck: [["path",{d:"m9 10 2 2 4-4"}],["rect",{width:"20",height:"14",x:"2",y:"3",rx:"2"}],["path",{d:"M12 17v4"}],["path",{d:"M8 21h8"}]],
    SquarePen: [["path",{d:"M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"}],["path",{d:"M18.375 2.625a1 1 0 0 1 3 3l-9.013 9.014a2 2 0 0 1-.853.505l-2.873.84a.5.5 0 0 1-.62-.62l.84-2.873a2 2 0 0 1 .506-.852z"}]],
    FolderClosed: [["path",{d:"M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"}],["path",{d:"M2 10h20"}]],
    Bell: [["path",{d:"M10.268 21a2 2 0 0 0 3.464 0"}],["path",{d:"M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326"}]],
    Pin: [["path",{d:"M12 17v5"}],["path",{d:"M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"}]],
    Box: [["path",{d:"M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z"}],["path",{d:"m3.3 7 8.7 5 8.7-5"}],["path",{d:"M12 22V12"}]],
    FolderOpen: [["path",{d:"m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"}]],
    Star: [["path",{d:"M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z"}]],
    Zap: [["path",{d:"M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"}]],
    ClipboardCheck: [["rect",{width:"8",height:"4",x:"8",y:"2",rx:"1",ry:"1"}],["path",{d:"M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"}],["path",{d:"m9 14 2 2 4-4"}]],
    ArrowDown: [["path",{d:"M12 5v14"}],["path",{d:"m19 12-7 7-7-7"}]],
    ArrowUp: [["path",{d:"m5 12 7-7 7 7"}],["path",{d:"M12 19V5"}]],
    CircleCheck: [["circle",{cx:"12",cy:"12",r:"10"}],["path",{d:"m9 12 2 2 4-4"}]],
    HardDrive: [["path",{d:"M10 16h.01"}],["path",{d:"M2.212 11.577a2 2 0 0 0-.212.896V18a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-5.527a2 2 0 0 0-.212-.896L18.55 5.11A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"}],["path",{d:"M21.946 12.013H2.054"}],["path",{d:"M6 16h.01"}]],
    Laptop: [["path",{d:"M18 5a2 2 0 0 1 2 2v8.526a2 2 0 0 0 .212.897l1.068 2.127a1 1 0 0 1-.9 1.45H3.62a1 1 0 0 1-.9-1.45l1.068-2.127A2 2 0 0 0 4 15.526V7a2 2 0 0 1 2-2z"}],["path",{d:"M20.054 15.987H3.946"}]],
    Smartphone: [["rect",{width:"14",height:"20",x:"5",y:"2",rx:"2",ry:"2"}],["path",{d:"M12 18h.01"}]],
    Link2: [["path",{d:"M9 17H7A5 5 0 0 1 7 7h2"}],["path",{d:"M15 7h2a5 5 0 1 1 0 10h-2"}],["line",{x1:"8",x2:"16",y1:"12",y2:"12"}]],
    Check: [["path",{d:"M20 6 9 17l-5-5"}]],
  };
  function svgIcon(name, size) {
    var parts = DIALOG_ICONS[name] || [];
    var svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("width", String(size || 20));
    svg.setAttribute("height", String(size || 20));
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("fill", "none");
    svg.setAttribute("stroke", "currentColor");
    svg.setAttribute("stroke-width", "1.8");
    svg.setAttribute("stroke-linecap", "round");
    svg.setAttribute("stroke-linejoin", "round");
    svg.setAttribute("aria-hidden", "true");
    parts.forEach(function (part) {
      var node = document.createElementNS("http://www.w3.org/2000/svg", part[0]);
      Object.keys(part[1]).forEach(function (attr) { node.setAttribute(attr, String(part[1][attr])); });
      svg.appendChild(node);
    });
    return svg;
  }

  var dialogEl = document.getElementById("app-dialog");
  var dialogTitleEl = document.getElementById("app-dialog-title");
  var dialogBodyEl = document.getElementById("app-dialog-body");
  var dialogCloseEl = document.getElementById("app-dialog-close");
  var dialogOpener = null;
  var dialogActive = false;

  function focusDialogTarget(options) {
    var target = options && options.initialFocus ? options.initialFocus() : null;
    if (!target && options && options.initialFocusId) target = document.getElementById(options.initialFocusId);
    if (!target) target = dialogCloseEl;
    if (target && typeof target.focus === "function") target.focus({ preventScroll: true });
  }

  function openDialog(options) {
    if (!dialogEl || !dialogTitleEl || !dialogBodyEl) return;
    var alreadyOpen = !!dialogEl.open || dialogActive;
    if (!alreadyOpen) dialogOpener = (options && options.returnFocus) || document.activeElement;
    dialogActive = true;
    dialogTitleEl.textContent = options.title || "";
    dialogBodyEl.replaceChildren();
    if (options && typeof options.build === "function") options.build(dialogBodyEl);
    if (!alreadyOpen) {
      if (typeof dialogEl.showModal === "function") dialogEl.showModal();
      else dialogEl.setAttribute("open", "");
    }
    focusDialogTarget(options);
  }

  function closeDialog(restoreFocus) {
    if (!dialogEl || (!dialogActive && !dialogEl.open)) return;
    var opener = dialogOpener;
    dialogActive = false;
    dialogOpener = null;
    if (typeof dialogEl.close === "function") {
      if (dialogEl.open || typeof dialogEl.open === "undefined") dialogEl.close();
    } else {
      dialogEl.removeAttribute("open");
    }
    if (restoreFocus !== false && opener && typeof opener.focus === "function") {
      opener.focus({ preventScroll: true });
    }
  }

  if (dialogEl) {
    dialogEl.addEventListener("cancel", function (event) {
      event.preventDefault();
      closeDialog(true);
    });
    dialogEl.addEventListener("click", function (event) {
      if (event.target !== dialogEl) return;
      var rect = dialogEl.getBoundingClientRect();
      if (event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom) {
        closeDialog(true);
      }
    });
  }
  if (dialogCloseEl) dialogCloseEl.addEventListener("click", function () { closeDialog(true); });

  function dialogAction(options) {
    var button = el("button", "entry");
    button.type = "button";
    if (options.id) button.id = options.id;
    if (options.disabled) {
      button.disabled = true;
      button.setAttribute("aria-disabled", "true");
    }
    if (options.tile) {
      var tile = el("span", "tile" + (options.tileClass ? " " + options.tileClass : ""));
      tile.append(svgIcon(options.icon, 22));
      button.append(tile);
    } else {
      button.append(svgIcon(options.icon, 20));
    }
    var body = el("div", "a");
    body.append(el("div", "", options.title));
    if (options.subtitle) body.append(el("span", "sub", options.subtitle));
    button.append(body);
    if (options.unavailable) {
      button.append(el("span", "entry-status", options.unavailableLabel || "未实现"));
    } else {
      var arrow = svgIcon("ChevronRight", 16);
      arrow.setAttribute("class", "entry-chevron");
      button.append(arrow);
    }
    if (!options.disabled && typeof options.onClick === "function") {
      button.addEventListener("click", options.onClick);
    }
    return button;
  }

  function openManualPairing() {
    showDevices("pairing");
    openDevicesAdvanced("connect");
    var target = document.getElementById("connect-title");
    if (target && typeof target.scrollIntoView === "function") target.scrollIntoView({ block: "start" });
    var code = document.getElementById("connect-code");
    if (code && typeof code.focus === "function") code.focus({ preventScroll: true });
  }

  function openNearbyDiscovery() {
    showPage("directory");
    selectDirectory("nearby");
    var scan = document.getElementById("nearby-scan");
    if (scan && typeof scan.focus === "function") scan.focus({ preventScroll: true });
  }

  function showAddDeviceDialog() {
    openDialog({
      title: "添加设备",
      initialFocusId: "add-device-nearby",
      build: function (body) {
        body.append(
          dialogAction({
            id: "add-device-nearby",
            icon: "Monitor",
            tile: true,
            tileClass: "c2",
            title: "查找附近设备",
            subtitle: "扫描局域网；发现后仍需配对或显式信任",
            onClick: function () { closeDialog(false); openNearbyDiscovery(); },
          }),
          dialogAction({
            id: "add-device-manual",
            icon: "MonitorSmartphone",
            tile: true,
            tileClass: "c1",
            title: "手动连接与配对",
            subtitle: "使用配对码与核对码双向核验",
            onClick: function () { closeDialog(false); openManualPairing(); },
          })
        );
      },
    });
  }

  function showCreateDialog() {
    openDialog({
      title: "新建与连接",
      initialFocusId: "create-relay",
      returnFocus: ui("add-device"),
      build: function (body) {
        body.append(
          dialogAction({ icon: "ScanLine", tile: true, title: "扫一扫", subtitle: "暂未接入相机或图片识别", disabled: true, unavailable: true }),
          dialogAction({
            id: "create-relay",
            icon: "MonitorSmartphone",
            tile: true,
            tileClass: "c1",
            title: "设备接力",
            subtitle: "投送文本或接力内容",
            onClick: function () { closeDialog(false); openOptions("relay-tools"); },
          }),
          dialogAction({ icon: "UserRoundPlus", title: "添加联系人", subtitle: "当前仅支持会话内联系人备注", disabled: true, unavailable: true }),
          dialogAction({
            id: "create-add-device",
            icon: "Monitor",
            title: "添加设备",
            subtitle: "查找附近设备或手动配对",
            onClick: function () { showAddDeviceDialog(); },
          }),
          dialogAction({ icon: "Users", title: "发起群聊", subtitle: "暂未接入联系人选择与群创建", disabled: true, unavailable: true }),
          dialogAction({ icon: "Radio", title: "快速组队", subtitle: "暂未接入局域网口令邀请", disabled: true, unavailable: true }),
          dialogAction({ icon: "Hash", title: "加入群组", subtitle: "暂未接入群编号申请", disabled: true, unavailable: true }),
          dialogAction({ icon: "Send", title: "面对面传输", subtitle: "可先用添加设备查找附近设备", disabled: true, unavailable: true }),
          dialogAction({ icon: "Bot", title: "添加智能助手", subtitle: "本机助手草稿位于“我的”页", disabled: true, unavailable: true })
        );
      },
    });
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
      renderNotificationEvents();
    } catch (error) {
      noticeStatus.className = "error";
      noticeStatus.textContent = "公告读取失败：" + (error && error.message ? error.message : "未知错误");
      renderNotificationEvents();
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
      await refreshActiveConversationDetail();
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
      await refreshActiveConversationDetail();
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
  let active = null, devices = [], directoryDevices = [], threads = [], inboxRequest = 0, directoryRequest = 0;
  let inboxStates = {};
  ["all", "unread", "devices"].forEach(function (key) {
    inboxStates[key] = { filter: key, threads: [], nextCursor: null, hasMore: false, loaded: false, loadingFirst: false, loadingMore: false, request: 0, totals: null, loadMoreError: "" };
  });
  const threadCache = new Map();
  var inboxLoadMoreButton = document.getElementById("inbox-load-more");
  var inboxLoadMoreStatus = document.getElementById("inbox-load-more-status");
  var inboxSearchScope = document.getElementById("inbox-search-scope");
  let fileTasks = new Map(), fileCapabilities = {};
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
  function shortId(value, length) { return String(value || "").replace(/[^0-9a-f]/gi, "").slice(0, length || 8); }
  function matches(c, d) {
    if (!d) return false;
    if (c.device && c.device.endpoint_id === d.endpoint_id && c.device.peer_id === d.peer_id && c.device.domain_id === d.domain_id) return true;
    if (Array.isArray(c.participants) && c.participants.length) {
      return c.participants.some(p => p.domain_id === d.domain_id && p.peer_id === d.peer_id);
    }
    return Array.isArray(c.messages) && c.messages.length && c.messages.every(m => m.counterparty &&
      m.counterparty.domain_id === d.domain_id && m.counterparty.peer_id === d.peer_id);
  }
  function endpoints(c) { return devices.filter(d => matches(c, d)); }
  function ownerDevices(c) { return directoryDevices.filter(d => matches(c, d)); }
  function remoteParticipant(c) {
    const participants = Array.isArray(c.participants) ? c.participants : [];
    if (!participants.length) return null;
    const localDomain = ui("send-local-domain").value.trim();
    const localPeer = ui("send-local-peer").value.trim();
    if (localDomain && localPeer) {
      const remote = participants.find(p => !(p.domain_id === localDomain && p.peer_id === localPeer));
      if (remote) return remote;
    }
    const named = participants.find(p => p.display_name);
    return named || participants[participants.length - 1];
  }
  function deviceStateInfo(c) {
    const entries = [];
    if (c.detail && Array.isArray(c.detail.participants)) {
      c.detail.participants.forEach(p => (p.endpoints || []).forEach(e => entries.push({state:e.state, expired:e.expired})));
    }
    ownerDevices(c).forEach(d => entries.push({state:d.state, expired:d.expired}));
    if (c.device) entries.push({state:c.device.state || "Unknown", expired:c.device.expired});
    if (!entries.length) return "unknown";
    if (entries.some(e => e.expired || e.state === "Expired" || e.state === "expired")) return "expired";
    if (entries.some(e => (e.state === "Active" || e.state === "active") && !e.expired)) return "active";
    if (entries.some(e => e.state === "Pending" || e.state === "pending")) return "pending";
    return "unknown";
  }
  function deviceStatusLabel(state) {
    if (state === "active") return "已验证 · 在线状态未知";
    if (state === "expired") return "绑定已过期";
    if (state === "pending") return "待确认";
    return "设备状态未知";
  }
  function objectPresentation(c) {
    const remote = remoteParticipant(c);
    const namedContact = remote && typeof remote.display_name === "string" && remote.display_name.trim().length > 0;
    const kind = c.kind === "group" ? "group" : (c.kind === "assistant" || c.kind === "bot") ? "assistant"
      : namedContact ? "contact"
      : (ownerDevices(c).length || c.device || (c.detail && Array.isArray(c.detail.participants) && c.detail.participants.some(p => Array.isArray(p.endpoints) && p.endpoints.length))) ? "device" : "contact";
    const cid = c.conversation_id || "";
    if (kind === "group") {
      const count = c.detail && Array.isArray(c.detail.members) ? c.detail.members.length : 0;
      return { kind, title: c.title || ("群组 " + cid.slice(0, 8)), status: count ? ("群组 · " + count + " 位成员") : "群组", icon: "Mountain" };
    }
    if (kind === "assistant") {
      return { kind, title: (remote && remote.display_name) || c.title || "本机助手", status: "本机助手 · 仅本地草稿", icon: "Bot" };
    }
    if (kind === "device") {
      const endpointId = (c.device && c.device.endpoint_id) || (ownerDevices(c)[0] && ownerDevices(c)[0].endpoint_id) ||
        (c.detail && Array.isArray(c.detail.participants) && c.detail.participants.map(p => (p.endpoints || [])[0]).find(e => e && e.endpoint_id) || {}).endpoint_id ||
        (remote && remote.endpoints && remote.endpoints[0] && remote.endpoints[0].endpoint_id) || "";
      const title = endpointId ? ("设备 " + endpointId.slice(0, 8)) : (remote && remote.peer_id ? ("设备 " + remote.peer_id.slice(0, 8)) : ("设备 " + cid.slice(0, 8)));
      return { kind, title, status: deviceStatusLabel(deviceStateInfo(c)), icon: "MonitorSmartphone" };
    }
    const name = remote && typeof remote.display_name === "string" ? remote.display_name.trim() : "";
    const title = name || ("联系人 " + ((remote && (remote.peer_id || remote.domain_id)) || cid).slice(0, 8));
    const avatar = (remote && remote.avatar) || {};
    let initials = avatar.initials || name || (remote && (remote.peer_id || remote.domain_id)) || cid;
    initials = Array.from(String(initials)).slice(0, 2).join("");
    const seed = String(avatar.seed || (remote && remote.peer_id) || cid);
    let sum = 0;
    for (let i = 0; i < seed.length; i += 1) sum += seed.charCodeAt(i);
    const palette = ["#c6d9fd", "#ffddb9", "#e8ddff", "#bdded2", "#fdd4be", "#daebbd", "#efdcbd", "#e0d9ff", "#f3d2d4"];
    return { kind, title, status: name ? "联系人 · 名称未验证" : "联系人 · 未命名", icon: "UserRound", initials, color: palette[sum % palette.length] };
  }
  function applyAvatar(node, pres, size) {
    const px = size || 40;
    node.className = "object-avatar avatar-" + pres.kind;
    node.style.width = px + "px";
    node.style.height = px + "px";
    node.replaceChildren();
    if (pres.kind === "contact") {
      node.textContent = pres.initials || "?";
      node.style.background = pres.color || "#d9d6ff";
      node.style.color = "#333";
    } else {
      node.append(svgIcon(pres.icon, Math.round(px * 0.52)));
      node.style.background = pres.kind === "group" ? "#d2eee3" : pres.kind === "device" ? "#e3e5ff" : "#eee4ff";
      node.style.color = pres.kind === "group" ? "#38766c" : pres.kind === "device" ? "#5255df" : "#7953cc";
    }
    return node;
  }
  function avatarNode(pres, size) { return applyAvatar(el("span", "object-avatar avatar-" + pres.kind), pres, size || 40); }
  function title(c) { return objectPresentation(c).title; }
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
    if (!c) return;
    const seq = ++detailRequest;
    c.detailLoading = true;
    c.detailError = "";
    try {
      var response = await fetch("/api/v1/conversations/" + encodeURIComponent(c.conversation_id), {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (seq !== detailRequest) return;
      if (!response.ok || !data) {
        const code = data && data.error ? data.error.code : ("HTTP " + response.status);
        throw new Error(code || "DETAIL_FAILED");
      }
      const previousTitle = c.title === undefined ? null : c.title;
      if (data && data.conversation) {
        c.title = data.conversation.title === undefined ? c.title : data.conversation.title;
        c.name_trusted = data.conversation.name_trusted === true;
      }
      const targetThread = threads.find(t => t.conversation_id === c.conversation_id) || threadCache.get(c.conversation_id);
      if (targetThread) {
        targetThread.title = c.title === undefined ? targetThread.title : c.title;
        targetThread.name_trusted = c.name_trusted === true;
        targetThread.detail = data;
        targetThread.detailLoading = false;
        targetThread.detailError = "";
      }
      c.detail = data;
      c.detailLoading = false;
      c.detailError = "";
      const cached = threadCache.get(c.conversation_id);
      if (cached) {
        cached.title = c.title === undefined ? cached.title : c.title;
        cached.name_trusted = c.name_trusted === true;
        cached.detail = data;
        cached.detailLoading = false;
        cached.detailError = "";
      }
      if (previousTitle !== (c.title === undefined ? null : c.title)) refreshInboxView();
      if (active && active.conversation_id === c.conversation_id) {
        active.detail = data;
        active.detailLoading = false;
        active.detailError = "";
        drawThread({ preserveAnchor: true });
      }
    } catch (error) {
      if (seq !== detailRequest) return;
      const message = error && error.message ? error.message : "未知错误";
      c.detailLoading = false;
      c.detailError = message;
      const targetThread = threads.find(t => t.conversation_id === c.conversation_id) || threadCache.get(c.conversation_id);
      if (targetThread) {
        targetThread.detailLoading = false;
        targetThread.detailError = message;
      }
      if (active && active.conversation_id === c.conversation_id) {
        active.detailLoading = false;
        active.detailError = message;
        drawThread({ preserveAnchor: true });
      }
    }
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
        drawThread({ initial: true });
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
    const anchor = captureTimelineAnchor();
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
        drawThread({ anchor: anchor });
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
    drawThread({ initial: true });
    applyQuickFilter();
    loadHistory(active);
    loadConversationDetail(active);
  }
  function messageLabel(m) {
    const type = (m && m.content_type) || "";
    if (type === "application/vnd.asend.resource" || (m && m.resource_transfer_id)) return "文件引用";
    if (type === "text/plain") return "文本消息";
    if (type.startsWith("image/")) return "图片消息";
    if (type.startsWith("audio/")) return "音频消息";
    if (type.startsWith("video/")) return "视频消息";
    return type || "消息";
  }
  function isResourceMessage(m) { return !!(m && (m.resource_transfer_id || m.content_type === "application/vnd.asend.resource")); }
  function isMediaMessage(m) { return !!(m && /^(image|audio|video)\//.test(m.content_type || "")); }
  function messagePlainText(m) {
    if (!m || isResourceMessage(m) || isMediaMessage(m)) return null;
    return typeof m.text === "string" ? m.text : null;
  }
  function messageBody(m) {
    if (isResourceMessage(m)) return "文件信息待获取";
    if (isMediaMessage(m)) return messageLabel(m);
    return messagePlainText(m) !== null ? messagePlainText(m) : messageLabel(m);
  }
  function pad2(value) { return String(value).padStart(2, "0"); }
  function formatShortTime(ms) {
    if (!Number.isFinite(Number(ms))) return "";
    const d = new Date(Number(ms));
    return pad2(d.getHours()) + ":" + pad2(d.getMinutes());
  }
  function dayKey(ms) {
    if (!Number.isFinite(Number(ms))) return "unknown";
    const d = new Date(Number(ms));
    return d.getFullYear() + "-" + d.getMonth() + "-" + d.getDate();
  }
  function dayLabel(ms) {
    if (!Number.isFinite(Number(ms))) return "";
    const d = new Date(Number(ms));
    const now = new Date();
    const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const dayStart = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
    const diff = Math.round((todayStart - dayStart) / 86400000);
    if (diff === 0) return "今天";
    if (diff === 1) return "昨天";
    if (d.getFullYear() === now.getFullYear()) return (d.getMonth() + 1) + "月" + d.getDate() + "日";
    return d.getFullYear() + "年" + (d.getMonth() + 1) + "月" + d.getDate() + "日";
  }
  function deliveryRequirementLabel(level) {
    const label = ({1:"尽力发送",2:"要求接受回执",3:"要求投递回执"})[Number(level)] || "未设置";
    return "投递要求：" + label;
  }
  function deliveryStateLabel(state) {
    const key = String(state || "").toUpperCase();
    const labels = {
      DELIVERED:"已送达", ACCEPTED:"已接受", ACK_WAIT:"等待回执", QUEUED:"排队中", SENDING:"发送中",
      UNKNOWN:"结果未知", REJECTED:"已拒绝", EXPIRED:"已过期", FAILED:"失败", CANCELLED:"已取消", LOCAL_WRITE:"已写入本机",
    };
    return labels[key] || key || "状态未知";
  }
  function deliveryResultSummary(deliveries) {
    const list = Array.isArray(deliveries) ? deliveries : [];
    if (!list.length) return "结果：尚无投递结果";
    if (list.length === 1) return "结果：" + deliveryStateLabel(list[0].state);
    const success = list.filter(function (item) {
      const state = String(item && item.state || "").toUpperCase();
      return state === "DELIVERED" || state === "ACCEPTED" || state === "LOCAL_WRITE";
    }).length;
    if (success === list.length) return "结果：全部完成（" + success + "/" + list.length + "）";
    if (success > 0) return "结果：部分完成（" + success + "/" + list.length + "）";
    return "结果：未完成（0/" + list.length + "）";
  }
  function transferStateLabel(state) {
    const key = String(state || "").toUpperCase();
    const labels = {
      LIST:"待领取", ARMED:"已就绪", WRITING:"接收中", CHECK:"校验中", READY:"待提交", COMMITTING:"提交中",
      SAVED:"已保存", PAUSED:"已暂停", RECOVER:"恢复中", CANCELLED:"已取消", REJECTED:"已拒绝", FAILED:"失败", UNKNOWN:"状态未知",
    };
    return labels[key] || key || "状态未知";
  }
  function formatBytes(bytes) {
    const value = Number(bytes);
    if (!Number.isFinite(value) || value < 0) return "大小待获取";
    if (value < 1024) return value + " 字节";
    if (value < 1024 * 1024) return (value / 1024).toFixed(1) + " KB";
    if (value < 1024 * 1024 * 1024) return (value / (1024 * 1024)).toFixed(1) + " MB";
    return (value / (1024 * 1024 * 1024)).toFixed(1) + " GB";
  }
  function findFileTask(transferId) {
    const base = fileTasks.get(transferId) || null;
    let detailItem = null;
    if (active && active.detail && active.detail.files && Array.isArray(active.detail.files.items)) {
      detailItem = active.detail.files.items.find(function (item) { return item && item.transfer_id === transferId; }) || null;
    }
    if (!base && !detailItem) return null;
    return Object.assign({}, detailItem || {}, base || {});
  }
  function renderFileCard(m) {
    const transferId = m.resource_transfer_id || "";
    const task = findFileTask(transferId);
    const card = el("div", "file-card");
    const body = el("div", "file-card-body");
    const icon = el("span", "file-card-icon");
    icon.append(svgIcon("FileText", 22));
    const info = el("div", "file-card-info");
    if (!task) {
      info.append(el("strong", "", "文件信息待获取"), el("small", "", "仅收到文件引用，尚未关联文件任务"));
      body.append(icon, info);
      card.append(body);
    } else {
      const name = task.name || task.file_name || task.filename || "文件名待获取";
      const size = formatBytes(task.total_bytes);
      const state = transferStateLabel(task.state);
      const progress = typeof task.progress_percent === "number" ? task.progress_percent + "%" : (typeof task.progress === "string" && task.progress ? task.progress : "进度待获取");
      info.append(el("strong", "", name), el("small", "", size + " · " + state + " · " + progress));
      body.append(icon, info);
      const open = el("button", "file-open", "查看文件任务");
      open.type = "button";
      open.addEventListener("click", function () { openFileTask(transferId); });
      card.append(body, open);
    }
    const diagnostics = el("details", "file-diagnostics");
    diagnostics.append(el("summary", "", "诊断详情"));
    diagnostics.append(el("span", "meta", "transfer_id " + transferId));
    if (task) diagnostics.append(el("span", "meta", "state " + String(task.state || "") + " · epoch " + String(task.epoch === undefined ? "未知" : task.epoch) + " · file_count " + String(task.file_count === undefined ? "未知" : task.file_count) + " · saved_evidence " + (task.saved_evidence ? "有" : "无")));
    card.append(diagnostics);
    return card;
  }
  function renderMediaPlaceholder(m) {
    const wrap = el("div", "message-media");
    const placeholder = el("div", "media-placeholder");
    const icon = el("span", "media-icon");
    icon.append(svgIcon("Image", 24));
    const text = el("div", "media-copy");
    text.append(el("strong", "", messageLabel(m)), el("small", "", "本地预览未授权"));
    placeholder.append(icon, text);
    wrap.append(placeholder);
    return wrap;
  }
  function senderName(m) {
    if (m.direction === "outgoing") return "我";
    const cp = m.counterparty;
    if (cp) {
      const profiles = (active && active.detail && Array.isArray(active.detail.participants) ? active.detail.participants : (active && active.participants) || []);
      const profile = profiles.find(function (p) { return p && p.domain_id === cp.domain_id && p.peer_id === cp.peer_id; });
      if (profile && profile.display_name) return profile.display_name;
      return "对方 " + String(cp.peer_id || cp.domain_id || "").slice(0, 8);
    }
    return "对方";
  }
  function openMessageActions(message, returnFocusNode) {
    const text = messagePlainText(message);
    openDialog({
      title: "消息操作",
      initialFocusId: text !== null ? "message-action-copy" : "app-dialog-close",
      returnFocus: returnFocusNode || document.activeElement,
      build: function (body) {
        body.append(
          dialogAction({
            id: "message-action-copy",
            icon: "Copy",
            title: "复制文本",
            subtitle: text !== null ? "仅复制正文，不含状态行" : "当前消息没有可复制的纯文本",
            disabled: text === null,
            unavailable: text === null,
            onClick: async function () {
              try {
                await writeClipboardText(text);
                closeDialog(true);
                sendStatus.className = "";
                sendStatus.textContent = "已复制消息文本";
              } catch (error) {
                sendStatus.className = "error";
                sendStatus.textContent = "复制失败：" + (error && error.message ? error.message : "未知错误");
              }
            },
          }),
          dialogAction({ icon: "MessageCircle", title: "引用回复", subtitle: "当前接口未提供引用消息能力", disabled: true, unavailable: true }),
          dialogAction({ icon: "Trash2", title: "撤回消息", subtitle: "已披露内容无法保证收回，当前接口未提供撤回", disabled: true, unavailable: true }),
          dialogAction({ icon: "Sparkles", title: "加入摘要", subtitle: "当前接口未提供消息摘要能力", disabled: true, unavailable: true })
        );
      },
    });
  }
  function renderMessageRow(m, pres) {
    const out = m.direction === "outgoing";
    const row = el("div", out ? "event message-row outgoing" : "event message-row");
    if (m.message_id) row.setAttribute("data-message-id", m.message_id);
    row.setAttribute("data-direction", m.direction || "unknown");
    const avatar = el("span");
    applyAvatar(avatar, out ? {kind:"contact", init:true, initials:"我", color:"#d9d6ff"} : pres, 38);
    row.append(avatar);
    const cloud = el("div", "message-cloud");
    const meta = el("div", "message-meta");
    meta.append(el("span", "message-sender", senderName(m)), el("span", "message-time", formatShortTime(m.created_ms)));
    cloud.append(meta);
    if (isResourceMessage(m)) {
      cloud.append(renderFileCard(m));
    } else if (isMediaMessage(m)) {
      cloud.append(renderMediaPlaceholder(m));
    } else {
      cloud.append(el("div", "message-body", messagePlainText(m) !== null ? messagePlainText(m) : messageLabel(m)));
    }
    const status = el("div", "message-status");
    status.append(el("span", "delivery-requirement", deliveryRequirementLabel(m.delivery)));
    status.append(el("span", "status-sep", " · "));
    status.append(el("span", "delivery-result", deliveryResultSummary(m.deliveries)));
    if (m.unread) {
      status.append(el("span", "status-sep", " · "));
      status.append(el("span", "message-unread", "未读"));
    }
    cloud.append(status);
    if (messagePlainText(m) !== null) {
      const actions = el("button", "message-actions");
      actions.type = "button";
      actions.setAttribute("aria-label", "消息操作");
      actions.setAttribute("title", "消息操作");
      actions.append(svgIcon("Ellipsis", 16));
      actions.addEventListener("click", function () {
        actions.focus({ preventScroll: true });
        openMessageActions(m, actions);
      });
      cloud.append(actions);
    }
    row.append(cloud);
    return row;
  }
  function timelineEventRows(t) {
    if (t && typeof t.querySelectorAll === "function") return Array.prototype.slice.call(t.querySelectorAll(".event"));
    if (t && Array.isArray(t.children)) return t.children.filter(function (child) { return child && typeof child.className === "string" && child.className.indexOf("event") >= 0; });
    return [];
  }
  function captureTimelineAnchor() {
    const t = ui("timeline");
    if (!t || typeof t.getBoundingClientRect !== "function") return null;
    const tr = t.getBoundingClientRect();
    const rows = timelineEventRows(t);
    for (let i = 0; i < rows.length; i += 1) {
      const rr = rows[i].getBoundingClientRect();
      if (rr.bottom > tr.top + 0.5) return { id: rows[i].getAttribute("data-message-id"), offset: rr.top - tr.top };
    }
    return null;
  }
  function restoreTimelineAnchor(t, anchor) {
    if (!t || !anchor || !anchor.id || typeof t.getBoundingClientRect !== "function") return false;
    const row = timelineEventRows(t).find(function (item) { return item.getAttribute("data-message-id") === anchor.id; });
    if (!row) return false;
    const offset = row.getBoundingClientRect().top - t.getBoundingClientRect().top;
    t.scrollTop += offset - anchor.offset;
    return true;
  }
  function listPreviewText(c, pres) {
    const last = c.last_message || (c.messages && c.messages.length ? c.messages[c.messages.length - 1] : null);
    if (!last) return pres.kind === "device" ? pres.status + " · 暂无消息" : "暂无消息";
    const dirLabel = last.direction === "outgoing" ? "发出" : last.direction === "incoming" ? "收到" : "";
    const body = typeof last.preview === "string" && last.preview ? last.preview : messageLabel(last);
    const text = (dirLabel ? dirLabel + " · " : "") + body;
    return pres.kind === "device" ? (pres.status + " · " + text) : text;
  }
  function remoteIdKey(c) { return c.conversation_id || ""; }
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
        status.className = "meta";
        status.textContent = "已保存备注";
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
  function addClass(node, cls) {
    if (!node) return node;
    const current = String(node.className || "").split(/\s+/).filter(function (item) { return item; });
    if (current.indexOf(cls) < 0) current.push(cls);
    node.className = current.join(" ");
    return node;
  }
  function isInfoPanelVisible() {
    const panel = document.getElementById("thread-info");
    if (!panel) return false;
    if (typeof panel.getBoundingClientRect === "function") {
      const rect = panel.getBoundingClientRect();
      if (rect && rect.width > 0 && rect.height > 0) {
        if (typeof window.getComputedStyle === "function") return window.getComputedStyle(panel).display !== "none";
        return true;
      }
      if (rect && rect.width > 0) return true;
    }
    return !!panel.offsetWidth;
  }
  function setInfoPanel(open, restoreFocus) {
    const app = ui("app");
    if (app) app.setAttribute("data-info", open ? "open" : "closed");
    const toggle = document.getElementById("toggle-info");
    if (toggle) toggle.setAttribute("aria-expanded", String(!!open));
    if (!open && restoreFocus && toggle && typeof toggle.focus === "function") toggle.focus({ preventScroll: true });
  }
  async function openFileTask(transferId) {
    showPage("files");
    if (filesEl.querySelectorAll) {
      Array.prototype.forEach.call(filesEl.querySelectorAll(".file-task"), function (card) {
        card.className = String(card.className || "").split(/\s+/).filter(function (item) { return item && item !== "selected"; }).join(" ");
      });
    }
    if (!fileTasks.has(transferId) && !(active && active.detail && active.detail.files && Array.isArray(active.detail.files.items) && active.detail.files.items.some(function (item) { return item.transfer_id === transferId; }))) {
      await loadFiles();
    }
    let card = null;
    if (filesEl.querySelector) card = filesEl.querySelector('.file-task[data-transfer-id="' + transferId + '"]');
    if (!card && Array.isArray(filesEl.children)) {
      card = filesEl.children.find(function (child) { return child && typeof child.getAttribute === "function" && child.getAttribute("data-transfer-id") === transferId; }) || null;
    }
    if (!card) {
      if (filesMessage) {
        filesMessage.className = "error";
        filesMessage.textContent = "未找到对应的文件任务：" + String(transferId || "").slice(0, 12);
      }
      return;
    }
    addClass(card, "selected");
    if (typeof card.scrollIntoView === "function") card.scrollIntoView({ block: "center" });
    if (typeof card.focus === "function") card.focus({ preventScroll: true });
    if (filesMessage) {
      filesMessage.className = "";
      filesMessage.textContent = "已定位文件任务：" + String(transferId || "").slice(0, 12);
    }
  }
  function isGroupConversation(c) {
    return !!(c && (c.kind === "group" || (c.detail && c.detail.kind === "group")));
  }
  function conversationCapabilities(c) {
    return (c && c.detail && c.detail.capabilities) || {};
  }
  const AVATAR_PALETTE = ["#c6d9fd", "#ffddb9", "#e8ddff", "#bdded2", "#fdd4be", "#daebbd", "#efdcbd", "#e0d9ff", "#f3d2d4"];
  function profilePresentation(profile, fallbackId) {
    const name = profile && typeof profile.display_name === "string" ? profile.display_name.trim() : "";
    const avatar = (profile && profile.avatar) || {};
    const rawId = (profile && (profile.peer_id || profile.domain_id)) || fallbackId || "?";
    let initials = avatar.initials || name || rawId;
    initials = Array.from(String(initials)).slice(0, 2).join("");
    const seed = String(avatar.seed || rawId);
    let sum = 0;
    for (let i = 0; i < seed.length; i += 1) sum += seed.charCodeAt(i);
    return {
      kind: "contact",
      title: name || ("成员 " + (shortId(rawId, 8) || String(rawId).slice(0, 8))),
      initials: initials || "?",
      color: AVATAR_PALETTE[sum % AVATAR_PALETTE.length],
    };
  }
  const MEMBER_EFFECTIVE_LABELS = { allow: "允许", deny: "拒绝", inherit: "继承" };
  const MEMBER_REASON_LABELS = {
    no_rule: "未配置规则，继承默认",
    explicit: "显式规则",
    expired: "规则已过期，继承默认",
    member_revoked: "成员已撤销",
  };
  function memberEffectiveInfo(member) {
    const eff = member && member.effective;
    const value = eff && typeof eff === "object" ? eff.effective : (typeof eff === "string" ? eff : "inherit");
    const reason = eff && typeof eff === "object" ? eff.reason : ((member && member.reason) || "");
    const expired = !!(member && (member.expired || (eff && eff.expired)));
    const label = member && member.revoked ? "已撤销" : (MEMBER_EFFECTIVE_LABELS[value] || value || "未知");
    return { value: value || "inherit", reason: reason || "", expired: expired, label: label, reasonLabel: MEMBER_REASON_LABELS[reason] || reason || "服务端未说明" };
  }
  function pickLatestNotice(notices) {
    const list = Array.isArray(notices) ? notices.slice() : [];
    if (!list.length) return null;
    list.sort(function (a, b) {
      const pendingDiff = (b.needs_acknowledgement ? 1 : 0) - (a.needs_acknowledgement ? 1 : 0);
      if (pendingDiff !== 0) return pendingDiff;
      return Number(b.updated_ms || 0) - Number(a.updated_ms || 0);
    });
    return list[0];
  }
  function pendingNoticeFor(c) {
    if (!isGroupConversation(c) || !c.detail || !Array.isArray(c.detail.notices)) return null;
    const pending = c.detail.notices.filter(function (notice) { return notice && notice.needs_acknowledgement; });
    if (!pending.length) return null;
    pending.sort(function (a, b) { return Number(b.updated_ms || 0) - Number(a.updated_ms || 0); });
    return pending[0];
  }
  function renderNoticeStrip() {
    const strip = document.getElementById("notice-strip");
    if (!strip) return;
    const notice = pendingNoticeFor(active);
    if (!notice) {
      strip.hidden = true;
      strip.replaceChildren();
      strip.removeAttribute("data-notice-id");
      strip.removeAttribute("data-version");
      return;
    }
    strip.replaceChildren();
    strip.setAttribute("data-notice-id", notice.notice_id);
    strip.setAttribute("data-version", String(notice.version));
    const icon = el("span", "notice-strip-icon");
    icon.append(svgIcon("Megaphone", 17));
    strip.append(
      icon,
      el("b", "", "群公告"),
      el("span", "notice-strip-body", String(notice.body || "")),
      el("span", "notice-strip-state", notice.needs_acknowledgement ? "待确认" : "已确认")
    );
    const arrow = el("span", "notice-strip-arrow");
    arrow.append(svgIcon("ChevronRight", 15));
    strip.append(arrow);
    strip.hidden = false;
  }
  function explicitRemoteParticipant(c) {
    if (!c) return null;
    const detail = c.detail;
    const profiles = detail && Array.isArray(detail.participants) ? detail.participants : (Array.isArray(c.participants) ? c.participants : []);
    if (!profiles.length) return null;
    const localDomain = ui("send-local-domain") ? ui("send-local-domain").value.trim().toLowerCase() : "";
    const localPeer = ui("send-local-peer") ? ui("send-local-peer").value.trim().toLowerCase() : "";
    let remaining = profiles.slice();
    if (localDomain && localPeer) {
      remaining = remaining.filter(function (p) {
        return !(String(p.domain_id || "").toLowerCase() === localDomain && String(p.peer_id || "").toLowerCase() === localPeer);
      });
    }
    if (remaining.length === 1) return remaining[0];
    const named = remaining.filter(function (p) { return p && typeof p.display_name === "string" && p.display_name.trim(); });
    if (named.length === 1) return named[0];
    if (profiles.length === 1) return profiles[0];
    return null;
  }
  function renderIdentityDetails(c, detail, info) {
    const profiles = detail && Array.isArray(detail.participants) ? detail.participants : (Array.isArray(c.participants) ? c.participants : []);
    const identityEntries = [];
    profiles.forEach(function (p) { (p.endpoints || []).forEach(function (e) { identityEntries.push(e); }); });
    ownerDevices(c).forEach(function (d) { if (d.endpoint_id) identityEntries.push(d); });
    if (!identityEntries.length) return;
    const identity = el("details");
    identity.append(el("summary", "", "查看设备标识"));
    identityEntries.forEach(function (entry) {
      const state = entry.expired ? "Expired" : (entry.state || "Unknown");
      identity.append(el("p", "meta", "端点 " + String(entry.endpoint_id || "未知").slice(0, 16) + " · " + state));
    });
    info.append(identity);
  }
  function renderSharedFiles(c, detail, caps, info) {
    const section = el("section", "info-block");
    section.id = "info-files";
    const head = el("div", "info-block-head");
    const title = el("strong", "", "共享文件");
    const all = el("button", "", "全部");
    all.type = "button";
    all.id = "info-files-all";
    const arrow = svgIcon("ChevronRight", 15);
    all.append(arrow);
    head.append(title, all);
    section.append(head);
    info.append(section);
    if (caps.conversation_files === false || !detail.files || detail.files.state === "unavailable") {
      all.disabled = true;
      all.title = "共享文件关联未开放";
      section.append(el("p", "meta", "共享文件关联尚未接入"));
      return;
    }
    all.addEventListener("click", function () { showPage("files"); });
    const items = Array.isArray(detail.files.items) ? detail.files.items : [];
    if (!items.length) {
      section.append(el("p", "meta", "该会话暂无共享文件"));
      return;
    }
    const list = el("div", "info-file-list");
    items.slice(0, 3).forEach(function (item) {
      const row = el("button", "info-file-row");
      row.type = "button";
      row.setAttribute("data-transfer-id", item.transfer_id || "");
      const icon = el("span", "info-file-icon");
      icon.append(svgIcon("FileText", 20));
      const body = el("span", "a");
      const name = item.name || item.file_name || item.filename || "文件名待获取";
      body.append(el("strong", "", name), el("small", "", formatBytes(item.total_bytes) + " · " + transferStateLabel(item.state)));
      row.append(icon, body);
      row.addEventListener("click", function () { openFileTask(item.transfer_id); });
      list.append(row);
    });
    section.append(list);
  }
  function renderContactInfo(c, detail, caps, info) {
    const note = el("section", "info-block");
    note.id = "info-note";
    const head = el("div", "info-block-head");
    head.append(el("strong", "", "备注"));
    note.append(head);
    if (caps.contact_profiles === false) {
      note.append(el("p", "meta", "联系人资料未开放，暂不可编辑备注"));
    } else {
      const remote = explicitRemoteParticipant(c);
      if (!remote) note.append(el("p", "meta", "对端身份尚不明确，暂不可编辑备注"));
      else contactForm(remote).forEach(function (node) { note.append(node); });
    }
    info.append(note);
    renderSharedFiles(c, detail, caps, info);
  }
  function renderDeviceInfo(c, detail, caps, info) {
    const box = el("section", "info-block info-device");
    box.id = "info-device";
    const head = el("div", "info-block-head");
    head.append(el("strong", "", "设备状态"));
    box.append(head);
    box.append(el("p", "meta", deviceStatusLabel(deviceStateInfo(c))));
    const entries = [];
    if (Array.isArray(detail.participants)) detail.participants.forEach(function (p) { (p.endpoints || []).forEach(function (e) { entries.push(e); }); });
    if (!entries.length) ownerDevices(c).forEach(function (d) { if (d.endpoint_id) entries.push(d); });
    if (entries.length) {
      const list = el("div", "info-endpoint-list");
      entries.forEach(function (entry) {
        const state = entry.expired ? "Expired" : (entry.state || "Unknown");
        list.append(el("p", "meta", "端点 " + String(entry.endpoint_id || "未知").slice(0, 16) + " · " + state));
      });
      box.append(list);
    }
    const send = el("button", "info-primary-button", "打开投送设置");
    send.type = "button";
    send.id = "info-device-send";
    const list = endpoints(c);
    if (!list.length) {
      send.disabled = true;
      send.title = "无有效绑定，无法投送";
      box.append(send, el("p", "meta", "当前没有可用的已验证端点，无法投送"));
    } else {
      send.addEventListener("click", function () {
        if (list.length === 1) target(list[0]);
        openOptions("targets");
      });
      box.append(send);
    }
    info.append(box);
  }
  function openPreferencesPage() {
    openPreferencesDialog("root", document.activeElement);
  }
  function renderGroupInfo(c, detail, caps, info) {
    const members = Array.isArray(detail.members) ? detail.members : [];
    const memberSection = el("section", "info-block");
    memberSection.id = "info-members";
    const memberHead = el("div", "info-block-head");
    const memberTitle = el("strong", "", "群成员");
    memberTitle.append(el("small", "", String(members.length)));
    const membersAll = el("button", "", "查看全部");
    membersAll.type = "button";
    membersAll.id = "info-members-all";
    membersAll.append(svgIcon("ChevronRight", 14));
    const membersAllowed = caps.group_members !== false;
    if (!membersAllowed) {
      membersAll.disabled = true;
      membersAll.setAttribute("aria-disabled", "true");
      membersAll.title = "成员信息未开放";
    } else {
      membersAll.addEventListener("click", function () { openMembersDialog(membersAll); });
    }
    memberHead.append(memberTitle, membersAll);
    memberSection.append(memberHead);
    if (!membersAllowed) {
      memberSection.append(el("p", "meta", "当前会话未开放成员信息"));
    } else if (!members.length) {
      memberSection.append(el("p", "meta", "暂无群成员数据"));
    } else {
      const profiles = Array.isArray(detail.participants) ? detail.participants : (Array.isArray(c.participants) ? c.participants : []);
      const grid = el("div", "member-grid");
      members.slice(0, 4).forEach(function (member) {
        const profile = profiles.find(function (p) { return p && p.domain_id === member.domain_id && p.peer_id === member.peer_id; }) || null;
        const mp = profilePresentation(profile, member.peer_id || member.domain_id || member.endpoint_id);
        const chip = el("button", "member-chip" + (member.revoked ? " revoked" : ""));
        chip.type = "button";
        chip.setAttribute("data-revoked", String(!!member.revoked));
        chip.setAttribute("data-domain-id", member.domain_id || "");
        chip.setAttribute("data-peer-id", member.peer_id || "");
        chip.setAttribute("aria-label", "查看成员 " + mp.title + (member.revoked ? "（已撤销）" : ""));
        chip.append(avatarNode(mp, 38), el("span", "member-chip-name", mp.title));
        chip.addEventListener("click", function () { openMembersDialog(chip); });
        grid.append(chip);
      });
      memberSection.append(grid);
    }
    info.append(memberSection);

    const actionSection = el("section", "info-block");
    const notices = Array.isArray(detail.notices) ? detail.notices : [];
    const latest = pickLatestNotice(notices);
    const noticesAllowed = caps.conversation_notices !== false;
    const annSubtitle = !noticesAllowed ? "当前会话未开放群公告" : latest ? ("第 " + latest.version + " 版 · " + (latest.needs_acknowledgement ? "待我确认" : "已确认")) : "暂无群公告";
    const ann = dialogAction({
      id: "info-announcement",
      icon: "Megaphone",
      title: "群公告",
      subtitle: annSubtitle,
      disabled: !noticesAllowed,
      unavailable: !noticesAllowed,
      unavailableLabel: "未开放",
      onClick: function () { openNoticeDialog(latest ? latest.notice_id : null, ann); },
    });
    const manageAllowed = caps.group_title === true || caps.group_members !== false || caps.conversation_notices !== false;
    const manage = dialogAction({
      id: "info-manage",
      icon: "ShieldCheck",
      title: "群管理",
      subtitle: manageAllowed ? "群名称、成员权限、公告与托管状态" : "群名称、成员与公告均未开放",
      disabled: !manageAllowed,
      unavailable: !manageAllowed,
      unavailableLabel: "未开放",
      onClick: function () { openGroupManageDialog(manage); },
    });
    actionSection.append(ann, manage);
    info.append(actionSection);

    renderSharedFiles(c, detail, caps, info);

    const prefSection = el("section", "info-block");
    prefSection.id = "info-prefs";
    const prefHead = el("div", "info-block-head");
    prefHead.append(el("strong", "", "个人偏好"));
    prefSection.append(prefHead);
    let reminderSubtitle = "跟随全局";
    if (prefsDoc && prefsDoc.preferences && prefsDoc.preferences.alerts) {
      const alerts = prefsDoc.preferences.alerts;
      reminderSubtitle = "跟随全局 · 通知" + (alerts.notifications_enabled ? "开启" : "关闭") + " · 声音" + (alerts.sound_enabled ? "开启" : "关闭") + (alerts.do_not_disturb ? " · 请勿打扰" : "");
    }
    const reminder = dialogAction({
      id: "info-reminder",
      icon: "Bell",
      title: "会话提醒",
      subtitle: reminderSubtitle,
      onClick: function () { openPreferencesPage(); },
    });
    const pin = dialogAction({
      id: "info-pin",
      icon: "Pin",
      title: "置顶会话",
      subtitle: "接口未提供会话级置顶，未实现",
      disabled: true,
      unavailable: true,
    });
    prefSection.append(reminder, pin);
    info.append(prefSection);
  }
  function renderInfoPanel(c, pres, info, historyMessages) {
    const detail = c.detail || null;
    const caps = detail && detail.capabilities ? detail.capabilities : {};
    const group = isGroupConversation(c);
    if (!group) {
      const profile = el("section", "info-block info-profile");
      profile.id = "info-profile";
      const top = el("div", "info-object");
      top.append(avatarNode(pres, 50));
      const topMeta = el("div", "info-object-meta");
      topMeta.append(el("strong", "", pres.title), el("p", "meta", pres.status));
      if (pres.kind === "contact") {
        const remote = explicitRemoteParticipant(c);
        if (remote) {
          const name = remote.display_name && String(remote.display_name).trim();
          topMeta.append(el("p", "meta", "成员 " + (name || pres.title) + (name ? " · 本地备注" : " · 未命名")));
        }
      }
      top.append(topMeta);
      profile.append(top);
      profile.append(el("p", "meta", (Array.isArray(historyMessages) ? historyMessages.length : 0) + " 条已加载消息 · " + Number(c.unread_count || 0) + " 条未读"));
      info.append(profile);
    }
    if (c.detailError) {
      const errorBox = el("section", "info-block info-error");
      errorBox.append(el("strong", "", "资料读取失败"));
      errorBox.append(el("p", "meta error", c.detailError));
      const retry = el("button", "info-retry", "重试加载资料");
      retry.type = "button";
      retry.id = "info-retry";
      retry.addEventListener("click", function () { loadConversationDetail(c); });
      errorBox.append(retry);
      info.append(errorBox);
      renderNoticeStrip();
      return;
    }
    if (!detail) {
      info.append(el("p", "meta", c.detailLoading ? "资料读取中…" : "资料尚未读取"));
      renderNoticeStrip();
      return;
    }
    if (pres.kind === "device") {
      renderDeviceInfo(c, detail, caps, info);
    } else if (group) {
      renderGroupInfo(c, detail, caps, info);
    } else if (pres.kind === "contact") {
      renderContactInfo(c, detail, caps, info);
    } else {
      info.append(el("p", "meta", "本机助手 · 仅本地草稿"));
    }
    if (pres.kind !== "group" && pres.kind !== "assistant") renderIdentityDetails(c, detail, info);
    info.append(el("p", "meta", "历史仅本机可见；标记已读仅在本机生效，不等同对端已读。"));
  }
  let noticeDialog = null;
  function noticesForConversationTarget(cid) {
    const target = threadCache.get(cid) || (active && active.conversation_id === cid ? active : null);
    return { target: target, detail: target && target.detail ? target.detail : null };
  }
  function openNoticeDialog(noticeId, opener) {
    if (!active) return;
    noticeDialog = { conversationId: active.conversation_id, noticeId: noticeId || null, error: "", status: "" };
    openDialog({
      title: "群公告",
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) { renderNoticeDialogInto(body); },
    });
  }
  function renderNoticeDialogInto(body) {
    if (!body || !noticeDialog) return;
    body.replaceChildren();
    const found = noticesForConversationTarget(noticeDialog.conversationId);
    const target = found.target;
    const detail = found.detail;
    if (target && target.detailError) {
      body.append(el("p", "meta error", "公告读取失败：" + target.detailError));
      return;
    }
    if (!detail) {
      body.append(el("p", "meta", "公告读取中…"));
      return;
    }
    const notices = (Array.isArray(detail.notices) ? detail.notices : []).slice();
    notices.sort(function (a, b) {
      if (noticeDialog.noticeId) {
        if (a.notice_id === noticeDialog.noticeId && b.notice_id !== noticeDialog.noticeId) return -1;
        if (b.notice_id === noticeDialog.noticeId && a.notice_id !== noticeDialog.noticeId) return 1;
      }
      return Number(b.updated_ms || 0) - Number(a.updated_ms || 0);
    });
    if (noticeDialog.error) body.append(el("p", "meta error notice-error", noticeDialog.error));
    if (noticeDialog.status) body.append(el("p", "meta notice-dialog-status", noticeDialog.status));
    if (!notices.length) {
      body.append(el("div", "empty", "暂无群公告"));
      return;
    }
    notices.forEach(function (notice) {
      const card = el("div", "notice-detail" + (notice.notice_id === noticeDialog.noticeId ? " focused" : ""));
      card.setAttribute("data-notice-id", notice.notice_id);
      const top = el("div", "notice-detail-top");
      top.append(
        el("strong", "", "群公告"),
        el("span", "notice-tag", "第 " + notice.version + " 版"),
        el("span", notice.needs_acknowledgement ? "notice-state" : "notice-state confirmed", notice.needs_acknowledgement ? "待我确认" : "已确认")
      );
      card.append(top);
      card.append(el("p", "notice-detail-body", String(notice.body || "")));
      const ackText = notice.acknowledged_version === null || notice.acknowledged_version === undefined
        ? "尚未确认"
        : "已确认第 " + notice.acknowledged_version + " 版";
      card.append(el("p", "meta", ackText + " · 更新于 " + new Date(Number(notice.updated_ms) || Date.now()).toLocaleString()));
      if (notice.needs_acknowledgement) {
        const ackButton = el("button", "notice-ack", "确认已知悉第 " + notice.version + " 版");
        ackButton.type = "button";
        ackButton.addEventListener("click", function () {
          ackNoticeFromDialog(noticeDialog.conversationId, notice.notice_id, notice.version, ackButton);
        });
        card.append(ackButton);
      } else {
        card.append(el("div", "notice-ack-done", "已确认第 " + notice.version + " 版"));
      }
      body.append(card);
    });
    body.append(el("p", "meta", "仅打开公告不会登记确认；公告更正后需重新确认。"));
  }
  async function loadConversationDetailForId(cid) {
    const target = threadCache.get(cid) || (active && active.conversation_id === cid ? active : null);
    if (target) return loadConversationDetail(target);
    return null;
  }
  async function refreshActiveConversationDetail() {
    if (!active) return;
    const target = threadCache.get(active.conversation_id) || active;
    await loadConversationDetail(target);
  }
  async function ackNoticeFromDialog(conversationId, noticeId, version, button) {
    if (button) { button.disabled = true; button.textContent = "确认中…"; }
    if (noticeDialog) { noticeDialog.error = ""; noticeDialog.status = ""; }
    try {
      const response = await fetch("/api/v1/notices/" + encodeURIComponent(noticeId) + "/ack", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({ operation_id: newOperationId(), version: version }),
      });
      const data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        const code = data && data.error ? data.error.code : "HTTP " + response.status;
        if (code === "VERSION_CONFLICT") {
          await loadNotices();
          await loadConversationDetailForId(conversationId);
          if (noticeDialog && noticeDialog.conversationId === conversationId) {
            noticeDialog.error = "公告版本已变更，已重新获取最新版本，请核对后再次确认";
            noticeDialog.status = "";
          }
        } else {
          throw new Error(code);
        }
      } else {
        await loadNotices();
        await loadConversationDetailForId(conversationId);
        if (noticeDialog && noticeDialog.conversationId === conversationId) {
          noticeDialog.error = "";
          noticeDialog.status = "已确认 " + noticeId + " 第 " + version + " 版";
        }
      }
    } catch (error) {
      if (noticeDialog && noticeDialog.conversationId === conversationId) {
        noticeDialog.error = "确认失败：" + (error && error.message ? error.message : "未知错误");
        noticeDialog.status = "";
      }
    }
    if (noticeDialog && dialogActive && dialogEl && dialogEl.open && noticeDialog.conversationId === conversationId) {
      renderNoticeDialogInto(dialogBodyEl);
    }
  }
  function openMembersDialog(opener) {
    if (!active) return;
    const c = active;
    const detail = c.detail || {};
    const caps = detail.capabilities || {};
    const members = Array.isArray(detail.members) ? detail.members : [];
    const profiles = Array.isArray(detail.participants) ? detail.participants : (Array.isArray(c.participants) ? c.participants : []);
    openDialog({
      title: "群成员 · " + members.length,
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) {
        if (caps.group_members === false) {
          body.append(el("p", "meta", "当前会话未开放成员信息"));
          return;
        }
        if (!members.length) {
          body.append(el("div", "empty", "暂无群成员数据"));
          return;
        }
        const list = el("div", "member-list");
        members.forEach(function (member) {
          const profile = profiles.find(function (p) { return p && p.domain_id === member.domain_id && p.peer_id === member.peer_id; }) || null;
          const mp = profilePresentation(profile, member.peer_id || member.domain_id);
          const info = memberEffectiveInfo(member);
          const row = el("button", "entry member-row" + (member.revoked ? " revoked" : ""));
          row.type = "button";
          row.setAttribute("data-domain-id", member.domain_id || "");
          row.setAttribute("data-peer-id", member.peer_id || "");
          row.setAttribute("data-effective", info.value);
          row.setAttribute("data-revoked", String(!!member.revoked));
          row.append(avatarNode(mp, 36));
          const rowBody = el("div", "a");
          rowBody.append(el("div", "", mp.title + (member.revoked ? " · 已撤销" : "")));
          rowBody.append(el("span", "sub", "服务端生效：" + info.label + "（" + info.reason + " · " + info.reasonLabel + "）" + (info.expired ? " · 规则已过期" : "")));
          row.append(rowBody);
          if (member.revoked) {
            row.disabled = true;
            row.setAttribute("aria-disabled", "true");
            row.append(el("span", "entry-status", "已撤销"));
          } else {
            const arrow = svgIcon("ChevronRight", 16);
            arrow.setAttribute("class", "entry-chevron");
            row.append(arrow);
            row.addEventListener("click", function () { openMemberPermissionDialog(member, profiles, c); });
          }
          list.append(row);
        });
        body.append(list);
        body.append(el("p", "meta", "成员权限以服务端生效结果为准；已撤销成员禁止提交权限。"));
      },
    });
  }
  function openMemberPermissionDialog(member, profiles, conversation) {
    const profile = (profiles || []).find(function (p) { return p && p.domain_id === member.domain_id && p.peer_id === member.peer_id; }) || null;
    const mp = profilePresentation(profile, member.peer_id || member.domain_id);
    const initial = memberEffectiveInfo(member);
    openDialog({
      title: "成员权限",
      initialFocusId: "app-dialog-close",
      build: function (body) {
        const summary = el("div", "member-perm-summary");
        summary.append(avatarNode(mp, 42));
        const summaryBody = el("div", "a");
        summaryBody.append(el("strong", "", mp.title));
        summaryBody.append(el("span", "meta", "服务端生效：" + initial.label + "（" + initial.reason + " · " + initial.reasonLabel + "）" + (initial.expired ? " · 规则已过期" : "")));
        summary.append(summaryBody);
        body.append(summary);

        const form = el("div", "member-perm-form");
        const permLabel = el("label", "", "权限");
        const permSelect = el("select");
        permSelect.id = "member-dialog-permission";
        [["inherit", "继承"], ["allow", "允许"], ["deny", "拒绝"]].forEach(function (pair) {
          const option = el("option", "", pair[1]);
          option.value = pair[0];
          permSelect.append(option);
        });
        permSelect.value = "inherit";
        permLabel.append(permSelect);
        const scopeLabel = el("label", "", "范围");
        const scopeSelect = el("select");
        scopeSelect.id = "member-dialog-scope";
        [["all", "全部"], ["messages", "消息"], ["files", "文件"]].forEach(function (pair) {
          const option = el("option", "", pair[1]);
          option.value = pair[0];
          scopeSelect.append(option);
        });
        scopeSelect.value = "all";
        scopeLabel.append(scopeSelect);
        const expiresLabel = el("label", "full", "到期时间（毫秒，可空）");
        const expiresInput = el("input");
        expiresInput.type = "number";
        expiresInput.min = "1";
        expiresInput.id = "member-dialog-expires";
        expiresLabel.append(expiresInput);
        form.append(permLabel, scopeLabel, expiresLabel);
        body.append(form);
        const save = el("button", "dialog-primary", "保存权限");
        save.type = "button";
        save.id = "member-dialog-save";
        save.disabled = true;
        const status = el("p", "meta", "读取权限版本中…");
        status.id = "member-dialog-status";
        status.setAttribute("role", "status");
        body.append(save, status);

        let groupVersion = null;
        const loadVersion = async function () {
          try {
            const response = await fetch("/api/v1/members", { cache: "no-store", headers: { "X-Asend-Token": token } });
            const data = await response.json().catch(function () { return null; });
            if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
            const group = (Array.isArray(data.groups) ? data.groups : []).find(function (item) { return item && item.conversation_id === conversation.conversation_id; });
            if (!group) {
              status.className = "meta error";
              status.textContent = "未找到该群的权限版本，暂不可保存";
              save.disabled = true;
              return;
            }
            groupVersion = Number(group.version);
            const serverMember = (Array.isArray(group.members) ? group.members : []).find(function (item) { return item.domain_id === member.domain_id && item.peer_id === member.peer_id; });
            const serverInfo = serverMember ? memberEffectiveInfo(serverMember) : initial;
            if (serverMember && serverMember.rule) {
              permSelect.value = serverMember.rule.permission || "inherit";
              scopeSelect.value = serverMember.rule.scope || "all";
              expiresInput.value = serverMember.rule.expires_at_ms === null || serverMember.rule.expires_at_ms === undefined ? "" : String(serverMember.rule.expires_at_ms);
            }
            summaryBody.replaceChildren();
            summaryBody.append(el("strong", "", mp.title));
            summaryBody.append(el("span", "meta", "服务端生效：" + serverInfo.label + "（" + serverInfo.reason + " · " + serverInfo.reasonLabel + "）" + (serverInfo.expired ? " · 规则已过期" : "")));
            status.className = "meta";
            status.textContent = "当前版本 " + groupVersion + " · 可提交权限";
            save.disabled = !!member.revoked;
          } catch (error) {
            status.className = "meta error";
            status.textContent = "权限版本读取失败：" + (error && error.message ? error.message : "未知错误");
            save.disabled = true;
          }
        };
        save.addEventListener("click", async function () {
          if (member.revoked || groupVersion === null) return;
          const expiresRaw = String(expiresInput.value || "").trim();
          const expires = expiresRaw === "" ? null : Number(expiresRaw);
          if (expires !== null && (!Number.isFinite(expires) || expires < 1)) {
            status.className = "meta error";
            status.textContent = "到期时间必须为大于 0 的毫秒数或留空";
            return;
          }
          save.disabled = true;
          status.className = "meta";
          status.textContent = "保存中…";
          try {
            const response = await fetch("/api/v1/members", {
              method: "PUT",
              cache: "no-store",
              headers: { "Content-Type": "application/json", "X-Asend-Token": token },
              body: JSON.stringify({
                operation_id: newOperationId(),
                conversation_id: conversation.conversation_id,
                member_domain: member.domain_id,
                member_peer: member.peer_id,
                base_version: groupVersion,
                permission: permSelect.value,
                scope: scopeSelect.value,
                expires_at_ms: expires,
              }),
            });
            const data = await response.json().catch(function () { return null; });
            if (!response.ok) {
              const code = data && data.error ? data.error.code : "HTTP " + response.status;
              if (code === "VERSION_CONFLICT") {
                await loadVersion();
                status.className = "meta error";
                status.textContent = "版本冲突，已刷新当前版本 " + groupVersion + "，请重试";
                save.disabled = !!member.revoked;
                return;
              }
              if (code === "MEMBER_REVOKED") {
                status.className = "meta error";
                status.textContent = "成员已撤销，禁止提交权限";
                save.disabled = true;
                return;
              }
              throw new Error(code);
            }
            groupVersion = Number(data.version);
            await loadConversationDetailForId(conversation.conversation_id);
            status.className = "meta";
            status.textContent = "已保存权限，版本 " + groupVersion;
            save.disabled = false;
          } catch (error) {
            status.className = "meta error";
            status.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
            save.disabled = false;
          }
        });
        loadVersion();
      },
    });
  }
  function openNoticeEditorPage() {
    closeDialog(false);
    if (!active) return;
    const c = active;
    const latest = pickLatestNotice(c.detail && Array.isArray(c.detail.notices) ? c.detail.notices : []);
    showPage("notifications");
    if (noticeConversationEl) noticeConversationEl.value = c.conversation_id;
    if (latest) {
      if (noticeIdEl) noticeIdEl.value = latest.notice_id;
      if (noticeBodyEl) noticeBodyEl.value = latest.body || "";
    } else {
      if (noticeIdEl) noticeIdEl.value = "group-main";
      if (noticeBodyEl) noticeBodyEl.value = "";
    }
    if (noticeStatus) {
      noticeStatus.className = "";
      noticeStatus.textContent = "已填入当前会话，可修正公告正文后发布 / 更正";
    }
    if (noticeBodyEl && typeof noticeBodyEl.scrollIntoView === "function") noticeBodyEl.scrollIntoView({ block: "center" });
    if (noticeBodyEl && typeof noticeBodyEl.focus === "function") noticeBodyEl.focus({ preventScroll: true });
  }
  function updateConversationTitle(conversation, title) {
    if (!conversation) return;
    const cid = conversation.conversation_id;
    const nextTitle = typeof title === "string" && title.trim() ? title.trim() : null;
    const targets = [
      conversation,
      threads.find(function (item) { return item && item.conversation_id === cid; }),
      threadCache.get(cid),
      active && active.conversation_id === cid ? active : null,
    ];
    targets.forEach(function (item) {
      if (!item) return;
      item.title = nextTitle;
      item.name_trusted = false;
    });
    refreshInboxView();
    if (active && active.conversation_id === cid) drawThread({ preserveAnchor: true });
  }
  function openGroupTitleDialog(conversation, opener) {
    if (!conversation) return;
    openDialog({
      title: "群名称",
      returnFocus: opener || document.activeElement,
      initialFocusId: "group-title-input",
      build: function (body) {
        const wrap = el("div", "group-title-editor");
        wrap.append(el("p", "meta", "仅保存本机显示的群名称（未验证），不代表已验证的远端群资料，也不会同步到其他成员。"));
        const label = el("label", "", "本机群名称（未验证）");
        const input = el("input");
        input.type = "text";
        input.id = "group-title-input";
        input.maxLength = 64;
        input.value = conversation.title || "";
        label.append(input);
        wrap.append(label);
        const status = el("p", "meta", "");
        status.id = "group-title-status";
        status.setAttribute("role", "status");
        wrap.append(status);
        const actions = el("div", "share-dialog-actions");
        const cancel = el("button", "dialog-ghost", "取消");
        cancel.type = "button";
        cancel.id = "group-title-cancel";
        cancel.addEventListener("click", function () { closeDialog(true); });
        const save = el("button", "dialog-primary", "保存");
        save.type = "button";
        save.id = "group-title-save";
        save.addEventListener("click", async function () {
          const title = String(input.value || "").trim();
          if (!title) {
            status.className = "meta error";
            status.textContent = "群名称不能为空";
            return;
          }
          if (Array.from(title).length > 64) {
            status.className = "meta error";
            status.textContent = "群名称不能超过 64 个字符";
            return;
          }
          save.disabled = true;
          status.className = "meta";
          status.textContent = "保存中…";
          try {
            const response = await fetch("/api/v1/conversations/" + encodeURIComponent(conversation.conversation_id) + "/title", {
              method: "PUT",
              cache: "no-store",
              headers: { "Content-Type": "application/json", "X-Asend-Token": token },
              body: JSON.stringify({ operation_id: newOperationId(), title: title }),
            });
            const data = await response.json().catch(function () { return null; });
            if (!response.ok) {
              const code = data && data.error && data.error.code ? data.error.code : "HTTP " + response.status;
              const message = data && data.error && data.error.message ? data.error.message : "";
              throw new Error(code + (message ? "：" + message : ""));
            }
            const savedTitle = data && data.title ? data.title : title;
            input.value = savedTitle;
            updateConversationTitle(conversation, savedTitle);
            status.className = "meta";
            status.textContent = "已保存本机群名称（未验证）：" + savedTitle;
            save.disabled = false;
          } catch (error) {
            status.className = "meta error";
            status.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
            save.disabled = false;
          }
        });
        actions.append(cancel, save);
        wrap.append(actions);
        body.append(wrap);
      },
    });
  }
  var hostingWizardState = null;
  var HOSTING_HEX16 = /^[0-9a-fA-F]{32}$/;
  var HOSTING_HEX32 = /^[0-9a-fA-F]{64}$/;
  var HOSTING_CHECK_LABELS = {
    discovery: "发现",
    reachability: "可达",
    trust: "可信",
    device_allow: "设备许可",
    group_delegation: "群委派",
    capacity: "容量",
    replica_verification: "副本校验",
    retrieval_path: "取件路径"
  };
  function hostingPost(path, body) {
    return fetch(path, {
      method: "POST",
      cache: "no-store",
      headers: { "Content-Type": "application/json", "X-Asend-Token": token },
      body: JSON.stringify(body),
    }).then(async function (response) {
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        var code = data && data.error && data.error.code ? data.error.code : "HTTP " + response.status;
        var message = data && data.error && data.error.message ? data.error.message : "";
        throw new Error(code + (message ? "：" + message : ""));
      }
      return data;
    });
  }
  function hostingInputValue(id) {
    var node = document.getElementById(id);
    return node ? String(node.value || "").trim() : "";
  }
  function hostingField(id, labelText, placeholder, value, maxLength) {
    var label = el("label", "", labelText + " ");
    var input = el("input");
    input.type = "text";
    input.id = id;
    input.placeholder = placeholder || "";
    input.maxLength = maxLength || 64;
    input.autocomplete = "off";
    if (value) input.value = value;
    label.append(input);
    return label;
  }
  function hostingNumberField(id, labelText, value, min) {
    var label = el("label", "", labelText + " ");
    var input = el("input");
    input.type = "number";
    input.id = id;
    input.min = String(min || 1);
    input.value = String(value);
    label.append(input);
    return label;
  }
  function hostingOptionCheckbox(id, labelText, checked) {
    var label = el("label", "hosting-check");
    var input = el("input");
    input.type = "checkbox";
    input.id = id;
    input.checked = !!checked;
    label.append(input, el("span", "", labelText));
    return label;
  }
  function hostingInitialLocal(field) {
    var candidates = field === "domain"
      ? ["send-local-domain", "runtime-domain", "connect-local-domain"]
      : ["send-local-peer", "runtime-peer", "connect-local-peer"];
    for (var i = 0; i < candidates.length; i++) {
      var node = document.getElementById(candidates[i]);
      if (node && String(node.value || "").trim()) return String(node.value).trim();
    }
    return "";
  }
  function readHostingWizardInputs(wizard) {
    var value = {
      endpoint: hostingInputValue("hosting-endpoint").toLowerCase(),
      serviceDomain: hostingInputValue("hosting-service-domain").toLowerCase(),
      servicePeer: hostingInputValue("hosting-service-peer").toLowerCase(),
      localDomain: hostingInputValue("hosting-local-domain").toLowerCase(),
      localPeer: hostingInputValue("hosting-local-peer").toLowerCase(),
      storageBytes: hostingInputValue("hosting-storage-bytes"),
      retentionMs: hostingInputValue("hosting-retention-ms"),
      filePath: hostingInputValue("hosting-file-path"),
      storage: !!(document.getElementById("hosting-action-storage") && document.getElementById("hosting-action-storage").checked),
      retrieve: !!(document.getElementById("hosting-action-retrieve") && document.getElementById("hosting-action-retrieve").checked),
    };
    if (!HOSTING_HEX32.test(value.endpoint)) throw new Error("设备端点 ID 必须是 64 位十六进制");
    if (!HOSTING_HEX16.test(value.serviceDomain) || !HOSTING_HEX16.test(value.servicePeer)) throw new Error("服务域 ID 与 Peer ID 必须是 32 位十六进制");
    if (!HOSTING_HEX16.test(value.localDomain) || !HOSTING_HEX16.test(value.localPeer)) throw new Error("操作者域 ID 与 Peer ID 必须是 32 位十六进制");
    var storageBytes = Number(value.storageBytes);
    var retentionMs = Number(value.retentionMs);
    if (!Number.isFinite(storageBytes) || storageBytes < 1 || Math.floor(storageBytes) !== storageBytes) throw new Error("存储配额必须是正整数");
    if (!Number.isFinite(retentionMs) || retentionMs < 1 || Math.floor(retentionMs) !== retentionMs) throw new Error("保留期必须是正整数毫秒");
    if (!value.storage) throw new Error("至少选择“存储”服务；取件路径可单独关闭");
    value.storageBytes = storageBytes;
    value.retentionMs = retentionMs;
    value.actions = [];
    if (value.storage) value.actions.push("storage");
    if (value.retrieve) value.actions.push("retrieve");
    return value;
  }
  function hostingSetupKey(conversationId, inputs) {
    return JSON.stringify([conversationId, inputs.endpoint, inputs.serviceDomain, inputs.servicePeer, inputs.localDomain, inputs.localPeer, inputs.storageBytes, inputs.retentionMs, inputs.actions]);
  }
  function hostingProjectionGroupData(wizard) {
    var projection = wizard.health || {};
    var items = Array.isArray(projection.items) ? projection.items : [];
    var grants = Array.isArray(projection.grants) ? projection.grants : [];
    var groupItems = items.filter(function (item) { return item && item.group_id === wizard.conversationId; });
    var activeItem = groupItems.find(function (item) { return item.assignment_state === "ACTIVE" || item.assignment_state === "PREPARING" || item.assignment_state === "DEGRADED"; }) || null;
    var groupGrant = grants.find(function (grant) {
      return grant && grant.kind === "group_delegation" && grant.group_id === wizard.conversationId && (grant.state === "granted" || grant.state === "active");
    }) || null;
    return { items: groupItems, activeItem: activeItem, groupGrant: groupGrant };
  }
  function setHostingFiles101Status(wizard, kind, message) {
    wizard.files101StatusKind = kind || "";
    wizard.files101StatusMessage = message || "";
    var status = document.getElementById("hosting-files101-status");
    if (status) {
      status.className = kind === "error" ? "hosting-status error" : (kind === "ok" ? "hosting-status ok" : "hosting-status");
      status.textContent = message || "";
    }
  }
  function hostingMemberIdentityFromUi() {
    var domain = hostingInputValue("hosting-member-domain").toLowerCase();
    var peer = hostingInputValue("hosting-member-peer").toLowerCase();
    if (!HOSTING_HEX16.test(domain) || !HOSTING_HEX16.test(peer)) throw new Error("成员域 ID 与 Peer ID 必须是 32 位十六进制");
    if (/^0+$/.test(domain) || /^0+$/.test(peer)) throw new Error("成员域 ID 与 Peer ID 不能为全零");
    return { domain: domain, peer: peer };
  }
  function hostingPositiveInteger(raw, label) {
    var value = Number(raw);
    if (!Number.isFinite(value) || value < 1 || Math.floor(value) !== value) throw new Error(label + "必须是正整数");
    return value;
  }
  function renderHostingFiles101(wizard) {
    var objectsBox = document.getElementById("hosting-files101-objects");
    var contributionsBox = document.getElementById("hosting-files101-contributions");
    if (!objectsBox || !contributionsBox) return;
    objectsBox.replaceChildren();
    contributionsBox.replaceChildren();
    if (!wizard.health) return;
    var objects = (Array.isArray(wizard.health.objects) ? wizard.health.objects : []).filter(function (object) {
      return object && object.group_id === wizard.conversationId && object.state === "PUBLISHED";
    });
    var contributions = (Array.isArray(wizard.health.contributions) ? wizard.health.contributions : []).filter(function (contribution) {
      return contribution && contribution.group_id === wizard.conversationId;
    });
    objectsBox.append(el("p", "meta", "已发布可取件对象：" + objects.length + "（仅已发布对象显示保存入口，未发布/已停止对象不提供）"));
    if (!objects.length) {
      objectsBox.append(el("p", "meta", "本群暂无可取件的已发布对象"));
    }
    objects.forEach(function (object) {
      var card = el("div", "hosting-status-card hosting-object-card");
      card.setAttribute("data-object-id", object.object_id || "");
      var head = el("div", "top");
      head.append(el("strong", "", "对象 " + String(object.object_id || "").slice(0, 12) + " · " + object.state));
      head.append(el("span", "state", "副本 " + object.replica_count));
      card.append(head);
      card.append(el("p", "meta", "大小 " + object.size_bytes + " 字节 · 保留至 " + object.retention_until_ms + " 毫秒时间戳 · 修订 " + object.revision));
      card.append(el("p", "meta", "对象 ID：" + object.object_id));
      var actions = el("div", "hosting-actions");
      var save = el("button", "dialog-primary", "保存到本机");
      save.type = "button";
      save.id = "hosting-save-" + object.object_id;
      save.addEventListener("click", function () { saveHostingObjectFromUi(wizard, object); });
      var contribute = el("button", "dialog-ghost", "允许协传此对象");
      contribute.type = "button";
      contribute.id = "hosting-contribute-enable-" + object.object_id;
      contribute.addEventListener("click", function () { enableHostingContributionFromUi(wizard, object); });
      actions.append(save, contribute);
      card.append(actions);
      objectsBox.append(card);
    });
    contributionsBox.append(el("p", "meta", "成员协传记录：" + contributions.length));
    if (!contributions.length) {
      contributionsBox.append(el("p", "meta", "暂无成员协传记录（下载或保存不会自动开启协传）"));
    }
    contributions.forEach(function (contribution) {
      var card = el("div", "hosting-status-card hosting-contribution-card");
      card.setAttribute("data-contribution-id", contribution.contribution_id || "");
      var head = el("div", "top");
      head.append(el("strong", "", "协传 " + String(contribution.contribution_id || "").slice(0, 12) + " · " + contribution.state));
      head.append(el("span", "state", "修订 " + contribution.revision));
      card.append(head);
      card.append(el("p", "meta", "群组：" + contribution.group_id));
      card.append(el("p", "meta", "对象：" + contribution.object_id));
      card.append(el("p", "meta", "成员：" + contribution.member_domain + " : " + contribution.member_peer));
      card.append(el("p", "meta", "最大带宽：" + contribution.max_bandwidth_bps + " bps · 有效期至：" + contribution.expires_at_ms + " 毫秒时间戳"));
      card.append(el("p", "meta", "已上传：" + contribution.uploaded_bytes + " 字节"));
      if (contribution.state === "EXPIRED") {
        card.append(el("p", "hosting-warning", "协传已过期或随托管撤销/清理失效：保留已上传字节记录，不再接受新上传；不会删除本机原件或已保存副本。"));
      }
      if (contribution.state === "ACTIVE") {
        var actions = el("div", "hosting-actions");
        var stop = el("button", "hosting-danger", "停用协传");
        stop.type = "button";
        stop.id = "hosting-stop-" + contribution.contribution_id;
        stop.addEventListener("click", function () { stopHostingContributionFromUi(wizard, contribution); });
        actions.append(stop);
        card.append(actions);
      }
      contributionsBox.append(card);
    });
  }
  async function saveHostingObjectFromUi(wizard, object) {
    if (wizard.files101Busy) return;
    var identity;
    var fileName;
    try {
      identity = hostingMemberIdentityFromUi();
      fileName = hostingInputValue("hosting-save-filename");
      if (!fileName || fileName === "." || fileName === ".." || fileName.indexOf("/") >= 0 || fileName.indexOf("\\") >= 0 || fileName.length > 255) {
        throw new Error("请填写安全的单文件名（不含路径分隔符）");
      }
    } catch (error) {
      setHostingFiles101Status(wizard, "error", "保存失败：" + (error && error.message ? error.message : "输入无效"));
      return;
    }
    wizard.files101Busy = true;
    setHostingFiles101Status(wizard, "", "保存中：正在经托管取件与真实本地文件提交屏障写入…");
    try {
      var saved = await hostingPost("/api/v1/hosting/objects/save", {
        operation_id: newOperationId(),
        local_domain: identity.domain,
        local_peer: identity.peer,
        object_id: object.object_id,
        file_name: fileName,
      });
      if (saved.state === "SAVED" && saved.member_saved === true && saved.saved_evidence === true && saved.saved_barrier === "FILE_COMMIT_BARRIER_COMPLETED") {
        setHostingFiles101Status(wizard, "ok", "已保存到本机（真实文件提交屏障）：state=SAVED · saved_evidence=是 · delivered_bytes=" + saved.delivered_bytes + " · transfer=" + saved.transfer_id + " · 文件：" + fileName);
      } else {
        setHostingFiles101Status(wizard, "error", "保存未完成：服务未返回真实 SAVED 证据（state=" + String(saved.state || "") + "）");
      }
      wizard.files101Busy = false;
      await loadHostingWizardProjection(wizard);
    } catch (error) {
      wizard.files101Busy = false;
      setHostingFiles101Status(wizard, "error", "保存失败：" + (error && error.message ? error.message : "未知错误"));
    }
  }
  async function enableHostingContributionFromUi(wizard, object) {
    if (wizard.files101Busy) return;
    var identity;
    var bandwidth;
    var expiresAtMs;
    try {
      identity = hostingMemberIdentityFromUi();
      var consent = !!(document.getElementById("hosting-contribute-consent") && document.getElementById("hosting-contribute-consent").checked);
      if (!consent) throw new Error("需先勾选设备所有者明确同意；成员协传默认关闭，不勾选不会发起");
      bandwidth = hostingPositiveInteger(hostingInputValue("hosting-contribute-bandwidth"), "协传最大带宽");
      var expiryRaw = hostingInputValue("hosting-contribute-expiry-ms");
      expiresAtMs = expiryRaw ? hostingPositiveInteger(expiryRaw, "协传到期时间戳") : object.retention_until_ms;
    } catch (error) {
      setHostingFiles101Status(wizard, "error", "启用协传失败：" + (error && error.message ? error.message : "输入无效"));
      return;
    }
    wizard.files101Busy = true;
    setHostingFiles101Status(wizard, "", "协传启用中：登记成员、对象、最大带宽与有效期…");
    try {
      var contribution = await hostingPost("/api/v1/hosting/contributions", {
        operation_id: newOperationId(),
        local_domain: identity.domain,
        local_peer: identity.peer,
        object_id: object.object_id,
        device_owner_consent: true,
        max_bandwidth_bps: bandwidth,
        expires_at_ms: expiresAtMs,
      });
      setHostingFiles101Status(wizard, "ok", "成员协传已启用：state=" + contribution.state + " · revision=" + contribution.revision + " · 最大带宽=" + contribution.max_bandwidth_bps + " bps · 到期=" + contribution.expires_at_ms + " · 已上传=" + contribution.uploaded_bytes + " 字节");
      wizard.files101Busy = false;
      await loadHostingWizardProjection(wizard);
    } catch (error) {
      wizard.files101Busy = false;
      setHostingFiles101Status(wizard, "error", "启用协传失败：" + (error && error.message ? error.message : "未知错误"));
    }
  }
  async function stopHostingContributionFromUi(wizard, contribution) {
    if (wizard.files101Busy) return;
    var identity;
    try {
      identity = hostingMemberIdentityFromUi();
    } catch (error) {
      setHostingFiles101Status(wizard, "error", "停用失败：" + (error && error.message ? error.message : "输入无效"));
      return;
    }
    wizard.files101Busy = true;
    setHostingFiles101Status(wizard, "", "停用中：停止新许可与新增提交…");
    try {
      var stopped = await hostingPost("/api/v1/hosting/contributions/stop", {
        operation_id: newOperationId(),
        local_domain: identity.domain,
        local_peer: identity.peer,
        contribution_id: contribution.contribution_id,
        expected_revision: contribution.revision,
      });
      setHostingFiles101Status(wizard, "ok", "成员协传已停用：state=" + stopped.state + " · uploaded_bytes=" + stopped.uploaded_bytes + " 字节；上传记录保留，不会删除本机原件或已保存副本。");
      wizard.files101Busy = false;
      await loadHostingWizardProjection(wizard);
    } catch (error) {
      wizard.files101Busy = false;
      setHostingFiles101Status(wizard, "error", "停用失败：" + (error && error.message ? error.message : "未知错误"));
    }
  }
  function renderHostingExisting(wizard) {
    var container = document.getElementById("hosting-existing");
    if (!container) return;
    container.replaceChildren();
    var projection = wizard.health;
    if (!projection) {
      container.append(el("p", "meta", "托管状态尚未读取"));
      return;
    }
    var data = hostingProjectionGroupData(wizard);
    container.append(el("p", "meta", "当前状态：" + projection.state + " · " + projection.reason_code + " · 全局可用=" + (projection.available ? "是" : "否")));
    if (!data.items.length) {
      container.append(el("p", "meta", "本群当前没有托管分配"));
    } else {
      data.items.forEach(function (item) {
        var box = el("div", "hosting-status-card");
        box.setAttribute("data-assignment-id", item.assignment_id || "");
        var head = el("div", "top");
        head.append(el("strong", "", "分配 " + String(item.assignment_id || "").slice(0, 12) + " · " + item.assignment_state + " · 修订 " + item.revision));
        head.append(el("span", "state", item.available ? "检查通过" : "未完全通过"));
        box.append(head);
        box.append(el("p", "meta", "健康：" + item.health + " · 写代次 " + item.writer_generation + " · 配额 " + item.quota_bytes + " 字节"));
        var checks = el("div", "hosting-checks");
        var grid = item.checks || {};
        Object.keys(HOSTING_CHECK_LABELS).forEach(function (key) {
          var check = grid[key] || { state: "unknown", reason_code: "UNKNOWN" };
          var row = el("span", "hosting-check-result hosting-state-" + check.state);
          row.setAttribute("data-check", key);
          row.textContent = HOSTING_CHECK_LABELS[key] + "：" + check.state + "（" + check.reason_code + "）";
          checks.append(row);
        });
        box.append(checks);
        if (Array.isArray(item.reason_codes) && item.reason_codes.length) {
          box.append(el("p", "meta", "原因码：" + item.reason_codes.join("、")));
        }
        container.append(box);
      });
    }
    if (data.groupGrant) {
      container.append(el("p", "meta", "群委派：" + String(data.groupGrant.grant_id).slice(0, 12) + " · " + data.groupGrant.state + " · 修订 " + data.groupGrant.revision));
    }
    var buttons = el("div", "hosting-actions");
    var refresh = el("button", "dialog-ghost", "刷新状态");
    refresh.type = "button";
    refresh.id = "hosting-refresh";
    refresh.addEventListener("click", function () { loadHostingWizardProjection(wizard); });
    buttons.append(refresh);
    if (data.groupGrant || data.items.some(function (item) { return item.assignment_state === "REVOKED" || item.assignment_state === "EXPIRED"; })) {
      var revoke = el("button", "hosting-danger", "撤销群托管");
      revoke.type = "button";
      revoke.id = "hosting-revoke";
      revoke.disabled = !!wizard.revoking;
      revoke.addEventListener("click", function () { revokeHostingWizard(wizard); });
      buttons.append(revoke);
    }
    container.append(buttons);
  }
  function updateHostingPreviewState(wizard) {
    var options = document.getElementById("hosting-options-form");
    var preview = document.getElementById("hosting-preview-box");
    if (options) options.hidden = wizard.stage === "preview" || wizard.stage === "running" || wizard.stage === "done" || wizard.stage === "error";
    if (preview) preview.hidden = wizard.stage === "options";
  }
  function showHostingPreview(wizard) {
    var inputs;
    try {
      inputs = readHostingWizardInputs(wizard);
    } catch (error) {
      setHostingStatus(wizard, "error", error && error.message ? error.message : "选项无效");
      return;
    }
    wizard.inputs = inputs;
    wizard.stage = "preview";
    var setupKey = hostingSetupKey(wizard.conversationId, inputs);
    if (!wizard.pending || wizard.pending.setupKey !== setupKey) {
      var now = Date.now();
      wizard.pending = {
        setupKey: setupKey,
        baseOp: newOperationId(),
        expiresAtMs: now + inputs.retentionMs,
        leaseUntilMs: now + inputs.retentionMs,
        filePath: inputs.filePath,
        importAttempt: 0,
      };
    } else {
      wizard.pending.filePath = inputs.filePath;
    }
    var box = document.getElementById("hosting-preview-box");
    if (!box) return;
    box.replaceChildren();
    var title = "确认托管预览";
    box.append(el("h4", "", title));
    var summary = el("div", "hosting-preview-list");
    summary.append(el("p", "meta", "群：" + wizard.conversationTitle + "（显示名未验证）· " + wizard.conversationId));
    summary.append(el("p", "meta", "设备端点：" + inputs.endpoint));
    summary.append(el("p", "meta", "服务主体：" + inputs.serviceDomain + " : " + inputs.servicePeer));
    summary.append(el("p", "meta", "本机操作者：" + inputs.localDomain + " : " + inputs.localPeer));
    summary.append(el("p", "meta", "允许服务：" + (inputs.storage ? "存储" : "") + (inputs.storage && inputs.retrieve ? "、" : "") + (inputs.retrieve ? "取件路径" : "") + "（默认不开放第三方上传、中继或公网入口）"));
    summary.append(el("p", "meta", "存储配额：" + inputs.storageBytes + " 字节 · 保留期：" + inputs.retentionMs + " 毫秒"));
    summary.append(el("p", "meta", "资料范围：" + (inputs.filePath ? ("仅导入所选单文件：" + inputs.filePath) : "不迁移任何文件；仅建立节点、设备许可、群委派、运行许可、分配与租约")));
    summary.append(el("p", "hosting-warning", "不会自动迁走私聊、旧附件或整个群；不会自动改用其他来源；完成检查以真实服务返回为准，未验证项不会显示为可用。"));
    box.append(summary);
    var actions = el("div", "hosting-actions");
    var back = el("button", "dialog-ghost", "返回修改");
    back.type = "button";
    back.id = "hosting-back";
    back.addEventListener("click", function () {
      if (wizard.stage === "running") return;
      wizard.stage = "options";
      wizard.error = "";
      updateHostingPreviewState(wizard);
      setHostingStatus(wizard, "", "已返回修改；预览没有写入任何托管记录");
    });
    var confirm = el("button", "dialog-primary", "确认开通托管");
    confirm.type = "button";
    confirm.id = "hosting-confirm";
    confirm.addEventListener("click", function () { runHostingConfirm(wizard); });
    actions.append(back, confirm);
    box.append(actions);
    updateHostingPreviewState(wizard);
    setHostingStatus(wizard, "", "预览已生成，尚未写入；请核对后点击“确认开通托管”");
  }
  function setHostingStatus(wizard, kind, message) {
    wizard.statusKind = kind || "";
    wizard.statusMessage = message || "";
    var status = document.getElementById("hosting-status");
    if (status) {
      status.className = kind === "error" ? "hosting-status error" : (kind === "ok" ? "hosting-status ok" : "hosting-status");
      status.textContent = message || "";
    }
  }
  function setHostingActionButtons(wizard) {
    var back = document.getElementById("hosting-back");
    var confirm = document.getElementById("hosting-confirm");
    var retry = document.getElementById("hosting-retry");
    if (back) back.disabled = wizard.stage === "running";
    if (confirm) confirm.disabled = wizard.stage === "running";
    if (retry) retry.disabled = wizard.stage === "running";
  }
  async function runHostingConfirm(wizard) {
    if (!wizard.pending || !wizard.inputs) return;
    wizard.stage = "running";
    wizard.error = "";
    updateHostingPreviewState(wizard);
    setHostingActionButtons(wizard);
    var oldRetry = document.getElementById("hosting-retry");
    if (oldRetry) oldRetry.remove();
    var inputs = wizard.inputs;
    var pending = wizard.pending;
    var base = pending.baseOp;
    var result = wizard.result || {};
    try {
      setHostingStatus(wizard, "", "确认中：登记设备节点…");
      var node = await hostingPost("/api/v1/hosting/nodes", {
        operation_id: base + "-node",
        local_domain: inputs.localDomain,
        local_peer: inputs.localPeer,
        endpoint_id: inputs.endpoint,
        service_domain: inputs.serviceDomain,
        service_peer: inputs.servicePeer,
        provider_kind: "self_hosted",
        tenant_id: null,
        instance_generation: 1,
        capabilities: inputs.actions,
      });
      result.nodeId = node.node_id;
      setHostingStatus(wizard, "", "确认中：登记设备许可与群委派…");
      var device = await hostingPost("/api/v1/hosting/grants/device", {
        operation_id: base + "-device",
        local_domain: inputs.localDomain,
        local_peer: inputs.localPeer,
        node_id: node.node_id,
        actions: inputs.actions,
        storage_limit_bytes: inputs.storageBytes,
        bandwidth_limit_bps: 1000000,
        retention_ms: inputs.retentionMs,
        expires_at_ms: pending.expiresAtMs,
        device_generation: 1,
      });
      var group = await hostingPost("/api/v1/hosting/grants/group", {
        operation_id: base + "-group",
        local_domain: inputs.localDomain,
        local_peer: inputs.localPeer,
        group_id: wizard.conversationId,
        node_id: node.node_id,
        actions: inputs.actions,
        storage_limit_bytes: inputs.storageBytes,
        bandwidth_limit_bps: 1000000,
        retention_ms: inputs.retentionMs,
        expires_at_ms: pending.expiresAtMs,
        device_generation: 1,
      });
      result.deviceGrantId = device.grant_id;
      result.groupGrantId = group.grant_id;
      result.groupGrantRevision = group.revision;
      setHostingStatus(wizard, "", "确认中：签发运行许可与创建分配…");
      var permit = await hostingPost("/api/v1/hosting/permits", {
        operation_id: base + "-permit",
        local_domain: inputs.localDomain,
        local_peer: inputs.localPeer,
        node_id: node.node_id,
        group_id: wizard.conversationId,
        device_grant_id: device.grant_id,
        group_grant_id: group.grant_id,
        expected_device_revision: device.revision,
        expected_group_revision: group.revision,
        expected_device_generation: 1,
        expected_instance_generation: node.instance_generation,
        expires_at_ms: pending.expiresAtMs,
      });
      var assignment = await hostingPost("/api/v1/hosting/assignments", {
        operation_id: base + "-assignment",
        local_domain: inputs.localDomain,
        local_peer: inputs.localPeer,
        permit_id: permit.grant_id,
      });
      result.assignmentId = assignment.assignment_id;
      setHostingStatus(wizard, "", "确认中：获取单写租约…");
      var lease = await hostingPost("/api/v1/hosting/leases", {
        operation_id: base + "-lease",
        local_domain: inputs.localDomain,
        local_peer: inputs.localPeer,
        assignment_id: assignment.assignment_id,
        lease_until_ms: pending.leaseUntilMs,
      });
      result.leaseId = lease.lease.lease_id;
      result.assignmentRevision = lease.assignment.revision;
      result.writerGeneration = lease.assignment.writer_generation;
      result.objectId = null;
      if (inputs.filePath) {
        if (!pending.filePath) pending.filePath = inputs.filePath;
        pending.importAttempt += 1;
        setHostingStatus(wizard, "", "确认中：复制并校验所选文件…");
        var imported = await hostingPost("/api/v1/hosting/objects/import", {
          operation_id: base + "-import-" + pending.importAttempt,
          local_domain: inputs.localDomain,
          local_peer: inputs.localPeer,
          assignment_id: assignment.assignment_id,
          lease_id: lease.lease.lease_id,
          writer_generation: lease.assignment.writer_generation,
          source_path: inputs.filePath,
          retention_ms: inputs.retentionMs,
        });
        result.objectId = imported.object_id;
      }
      wizard.result = result;
      wizard.stage = "done";
      wizard.pending = null;
      updateHostingPreviewState(wizard);
      setHostingActionButtons(wizard);
      var doneText = "托管配置已生效" + (result.objectId ? "，所选文件已发布为 PUBLISHED（副本已校验）" : "；未选择文件，未迁移任何旧附件或私聊内容") + "。请查看下方真实完成检查；未授权/未验证项不会显示为健康。";
      setHostingStatus(wizard, "ok", doneText);
      var doneBox = document.getElementById("hosting-preview-box");
      if (doneBox) {
        doneBox.replaceChildren();
        doneBox.append(el("h4", "", "开通结果"));
        doneBox.append(el("p", "meta", doneText));
        doneBox.append(el("p", "meta", "分配 " + String(result.assignmentId) + " · 租约 " + String(result.leaseId) + (result.objectId ? " · 对象 " + result.objectId : "")));
        var doneActions = el("div", "hosting-actions");
        var close = el("button", "dialog-primary", "完成并查看状态");
        close.type = "button";
        close.id = "hosting-done";
        close.addEventListener("click", function () { loadHostingWizardProjection(wizard); });
        doneActions.append(close);
        doneBox.append(doneActions);
      }
      await loadHostingWizardProjection(wizard);
    } catch (error) {
      wizard.stage = "error";
      wizard.error = error && error.message ? error.message : "未知错误";
      updateHostingPreviewState(wizard);
      setHostingActionButtons(wizard);
      setHostingStatus(wizard, "error", "开通失败：" + wizard.error + "（未完成的步骤不会显示为已生效；可重试）");
      var box = document.getElementById("hosting-preview-box");
      if (box) {
        box.replaceChildren();
        box.append(el("h4", "", "开通未完成"));
        box.append(el("p", "hosting-warning", "已完成的步骤保留真实记录；失败步骤未声称成功。修正原因后可重试，同一操作 ID 会幂等重放。"));
        var actions = el("div", "hosting-actions");
        var back = el("button", "dialog-ghost", "返回修改");
        back.type = "button";
        back.id = "hosting-back";
        back.addEventListener("click", function () {
          wizard.stage = "options";
          updateHostingPreviewState(wizard);
          setHostingStatus(wizard, "", "已返回修改");
        });
        var retry = el("button", "dialog-primary", "重试确认");
        retry.type = "button";
        retry.id = "hosting-retry";
        retry.addEventListener("click", function () { runHostingConfirm(wizard); });
        actions.append(back, retry);
        box.append(actions);
      }
      await loadHostingWizardProjection(wizard);
    }
  }
  async function revokeHostingWizard(wizard) {
    if (wizard.revoking) return;
    var inputs;
    try {
      inputs = wizard.inputs || readHostingWizardInputs(wizard);
    } catch (error) {
      setHostingStatus(wizard, "error", "撤销前请填写有效本机操作者域/Peer：" + (error && error.message ? error.message : "选项无效"));
      return;
    }
    var data = hostingProjectionGroupData(wizard);
    var localDomain = inputs.localDomain;
    var localPeer = inputs.localPeer;
    var targetGrant = data.groupGrant;
    var targetItems = data.items.filter(function (item) { return item.assignment_state === "REVOKED" || item.assignment_state === "ACTIVE" || item.assignment_state === "PREPARING" || item.assignment_state === "DEGRADED"; });
    if (!targetGrant && !targetItems.length) {
      setHostingStatus(wizard, "", "当前没有可撤销的群托管配置");
      return;
    }
    wizard.revoking = true;
    renderHostingExisting(wizard);
    try {
      setHostingStatus(wizard, "", "撤销中：停止新许可与新增提交…");
      if (targetGrant) {
        await hostingPost("/api/v1/hosting/grants/revoke", {
          operation_id: newOperationId(),
          local_domain: localDomain,
          local_peer: localPeer,
          grant_id: targetGrant.grant_id,
          expected_revision: targetGrant.revision,
        });
      } else {
        for (var i = 0; i < targetItems.length; i++) {
          await hostingPost("/api/v1/hosting/assignments/revoke", {
            operation_id: newOperationId(),
            local_domain: localDomain,
            local_peer: localPeer,
            assignment_id: targetItems[i].assignment_id,
            expected_revision: targetItems[i].revision,
          });
        }
      }
      await loadHostingWizardProjection(wizard);
      var after = hostingProjectionGroupData(wizard);
      var revokedItems = after.items.filter(function (item) { return item.assignment_state === "REVOKED" || item.assignment_state === "EXPIRED"; });
      var stopped = 0;
      var removed = 0;
      var erased = 0;
      for (var j = 0; j < revokedItems.length; j++) {
        var cleanup = await hostingPost("/api/v1/hosting/cleanup", {
          operation_id: newOperationId(),
          local_domain: localDomain,
          local_peer: localPeer,
          assignment_id: revokedItems[j].assignment_id,
        });
        stopped += Number(cleanup.objects_stopped || 0);
        removed += Number(cleanup.replicas_marked_removed || 0);
        erased += Number(cleanup.controlled_replicas_erased || 0);
      }
      wizard.revoking = false;
      setHostingStatus(wizard, "ok", "已撤销群委派与相关分配，停止签发新许可与新增提交；清理登记了 " + stopped + " 个对象、移除 " + removed + " 条受控副本记录、确认清除 " + erased + " 个受控内容副本，但 complete=false、user_local_copies_removed=false：未验证或声称删除用户本地/其他设备副本。");
      await loadHostingWizardProjection(wizard);
    } catch (error) {
      wizard.revoking = false;
      setHostingStatus(wizard, "error", "撤销失败：" + (error && error.message ? error.message : "未知错误"));
      await loadHostingWizardProjection(wizard);
    }
  }
  async function loadHostingWizardProjection(wizard) {
    try {
      var response = await fetch("/api/v1/hosting", { cache: "no-store", headers: { "X-Asend-Token": token } });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      wizard.health = data;
      renderHostingExisting(wizard);
      renderHostingFiles101(wizard);
      if (!wizard.files101StatusMessage) {
        setHostingFiles101Status(wizard, "", "已读取真实对象与协传记录；下载或保存不会自动开启协传");
      }
      if (!wizard.statusMessage) {
        setHostingStatus(wizard, "", "已读取真实托管状态；无证据项保持未知/不可用");
      } else if (wizard.stage === "options" && wizard.statusKind === "error" && wizard.statusMessage.indexOf("读取") >= 0) {
        setHostingStatus(wizard, "", "已读取真实托管状态");
      }
    } catch (error) {
      setHostingStatus(wizard, "error", "托管状态读取失败：" + (error && error.message ? error.message : "未知错误"));
    }
  }
  function openHostingWizard(conversation, opener) {
    if (!conversation) return;
    var wizard = {
      conversationId: conversation.conversation_id,
      conversationTitle: conversation.title || "未命名群组",
      stage: "options",
      health: null,
      inputs: null,
      pending: null,
      result: null,
      revoking: false,
      files101Busy: false,
      files101StatusKind: "",
      files101StatusMessage: "",
      statusKind: "",
      statusMessage: "",
    };
    hostingWizardState = wizard;
    openDialog({
      title: "群组托管",
      returnFocus: opener || document.activeElement,
      initialFocusId: "hosting-endpoint",
      build: function (body) {
        var wrap = el("div", "hosting-wizard");
        wrap.id = "hosting-wizard";
        wrap.setAttribute("data-conversation-id", wizard.conversationId);
        var status = el("p", "hosting-status", "读取托管状态中…");
        status.id = "hosting-status";
        status.setAttribute("role", "status");
        wrap.append(status);

        var form = el("div", "hosting-form");
        form.id = "hosting-options-form";
        form.append(
          hostingField("hosting-endpoint", "设备端点 ID（64 位十六进制）", "64 位十六进制端点 ID", "", 64),
          hostingField("hosting-service-domain", "服务域 ID（32 位十六进制）", "服务主体域 ID", "", 32),
          hostingField("hosting-service-peer", "服务 Peer ID（32 位十六进制）", "服务主体 Peer ID", "", 32),
          hostingField("hosting-local-domain", "操作者域 ID（32 位十六进制）", "当前本机成员域 ID", hostingInitialLocal("domain"), 32),
          hostingField("hosting-local-peer", "操作者 Peer ID（32 位十六进制）", "当前本机成员 Peer ID", hostingInitialLocal("peer"), 32),
          hostingNumberField("hosting-storage-bytes", "存储配额（字节）", 4096, 1),
          hostingNumberField("hosting-retention-ms", "保留期（毫秒）", 600000, 1),
          hostingField("hosting-file-path", "本机文件路径（可选，仅导入此单文件）", "留空则只配置托管服务，不迁移文件", "", 4096)
        );
        var checks = el("div", "hosting-option-checks");
        checks.append(
          hostingOptionCheckbox("hosting-action-storage", "允许提供存储服务", true),
          hostingOptionCheckbox("hosting-action-retrieve", "允许取件路径", true)
        );
        form.append(checks);
        form.append(el("p", "hosting-warning", "默认仅本机/受控托管：不自动迁移私聊、旧附件或整群；不默认开放第三方上传、中继或公网入口；不会自动接管。"));
        var optionActions = el("div", "hosting-actions");
        var preview = el("button", "dialog-primary", "预览影响");
        preview.type = "button";
        preview.id = "hosting-preview-button";
        preview.addEventListener("click", function () { showHostingPreview(wizard); });
        var cancel = el("button", "dialog-ghost", "取消");
        cancel.type = "button";
        cancel.id = "hosting-cancel-button";
        cancel.addEventListener("click", function () { closeDialog(true); });
        optionActions.append(cancel, preview);
        form.append(optionActions);
        wrap.append(form);

        var previewBox = el("div", "hosting-preview-box");
        previewBox.id = "hosting-preview-box";
        previewBox.hidden = true;
        wrap.append(previewBox);

        var existing = el("div", "hosting-existing");
        existing.id = "hosting-existing";
        wrap.append(existing);

        var files101 = el("div", "hosting-files101");
        files101.id = "hosting-files101";
        files101.append(el("h4", "", "成员取件与本地保存 / 成员协传"));
        var files101Form = el("div", "hosting-form hosting-files101-form");
        files101Form.append(
          hostingField("hosting-member-domain", "成员域 ID（32 位十六进制）", "取件/协传成员域 ID", hostingInitialLocal("domain"), 32),
          hostingField("hosting-member-peer", "成员 Peer ID（32 位十六进制）", "取件/协传成员 Peer ID", hostingInitialLocal("peer"), 32),
          hostingField("hosting-save-filename", "保存到本机的文件名（单文件名）", "例如 hosted-download.bin", "hosted-download.bin", 255),
          hostingNumberField("hosting-contribute-bandwidth", "协传最大带宽（bps）", 100000, 1),
          hostingField("hosting-contribute-expiry-ms", "协传到期时间戳（毫秒，留空使用所选对象保留期）", "留空=所选对象 retention_until_ms", "", 20),
          hostingOptionCheckbox("hosting-contribute-consent", "我作为设备所有者明确同意为所选对象提供成员协传（默认关闭，不勾选不会发起）", false)
        );
        files101.append(files101Form);
        var files101Status = el("p", "hosting-status", "读取对象与协传记录中…");
        files101Status.id = "hosting-files101-status";
        files101Status.setAttribute("role", "status");
        files101.append(files101Status);
        files101.append(el("p", "hosting-warning", "下载或保存不会自动开启成员供源/协传；启用协传必须显式勾选设备所有者同意并展示群组、对象、最大带宽、有效期与已上传字节；停用只停止新许可与新增提交，不删除个人原件或已保存副本。"));
        var files101Objects = el("div", "hosting-files101-list");
        files101Objects.id = "hosting-files101-objects";
        var files101Contributions = el("div", "hosting-files101-list");
        files101Contributions.id = "hosting-files101-contributions";
        files101.append(files101Objects, files101Contributions);
        wrap.append(files101);

        body.append(wrap);
        loadHostingWizardProjection(wizard);
      },
    });
  }
  function openGroupManageDialog(opener) {
    if (!active) return;
    const c = active;
    const detail = c.detail || {};
    const caps = detail.capabilities || {};
    const members = Array.isArray(detail.members) ? detail.members : [];
    const revokedCount = members.filter(function (member) { return member && member.revoked; }).length;
    const notices = Array.isArray(detail.notices) ? detail.notices : [];
    const latest = pickLatestNotice(notices);
    const titleAllowed = caps.group_title !== false;
    const membersAllowed = caps.group_members !== false;
    const noticesAllowed = caps.conversation_notices !== false;
    openDialog({
      title: "群管理",
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) {
        body.append(
          dialogAction({
            id: "manage-title",
            icon: "SquarePen",
            title: "群名称",
            subtitle: titleAllowed ? (c.title ? ("本机名称 · 未验证 · " + c.title) : "未设置 · 当前使用短标识") : "当前会话未开放群名称",
            disabled: !titleAllowed,
            unavailable: !titleAllowed,
            unavailableLabel: "未开放",
            onClick: function () { openGroupTitleDialog(c, opener || document.activeElement); },
          }),
          dialogAction({
            id: "manage-members",
            icon: "Users",
            title: "成员与权限",
            subtitle: membersAllowed ? (members.length + " 位成员" + (revokedCount ? " · " + revokedCount + " 位已撤销" : "")) : "当前会话未开放成员信息",
            disabled: !membersAllowed,
            unavailable: !membersAllowed,
            unavailableLabel: "未开放",
            onClick: function () { openMembersDialog(); },
          }),
          dialogAction({
            id: "manage-notices",
            icon: "Megaphone",
            title: "群公告",
            subtitle: noticesAllowed ? (latest ? ("第 " + latest.version + " 版 · " + (latest.needs_acknowledgement ? "待我确认" : "已确认")) : "暂无群公告") : "当前会话未开放群公告",
            disabled: !noticesAllowed,
            unavailable: !noticesAllowed,
            unavailableLabel: "未开放",
            onClick: function () { openNoticeDialog(latest ? latest.notice_id : null); },
          }),
          dialogAction({
            id: "manage-publish",
            icon: "SquarePen",
            title: "发布或更正公告",
            subtitle: noticesAllowed ? "前往通知中心填写公告 ID 与正文" : "当前会话未开放群公告",
            disabled: !noticesAllowed,
            unavailable: !noticesAllowed,
            unavailableLabel: "未开放",
            onClick: function () { openNoticeEditorDialog(latest, c, opener || document.activeElement); },
          }),
          dialogAction({
            id: "manage-hosting",
            icon: "MonitorCheck",
            title: "群组托管",
            subtitle: "自托管选项、预览、确认、完成检查与撤销",
            onClick: function () { openHostingWizard(c, opener || document.activeElement); },
          })
        );
      },
    });
  }
  function drawThread(options) {
    const opts = options || {};
    const history = ui("timeline"), info = ui("participant");
    if (loadOlderButton) {
      loadOlderButton.hidden = !active || !(active.has_more && active.next);
      loadOlderButton.textContent = "加载更早消息";
    }
    const canMeasure = history && typeof history.getBoundingClientRect === "function";
    const previousScrollTop = history && typeof history.scrollTop === "number" ? history.scrollTop : 0;
    const atBottomBefore = !canMeasure || history.scrollHeight <= history.clientHeight || (history.scrollHeight - previousScrollTop - history.clientHeight <= 2);
    const anchor = opts.anchor !== undefined ? opts.anchor : (opts.preserveAnchor === false ? null : captureTimelineAnchor());
    history.replaceChildren();
    info.replaceChildren();
    const infoTitleNode = document.getElementById("info-title");
    if (!active) {
      if (infoTitleNode) infoTitleNode.textContent = "会话信息";
      history.append(el("div","welcome","选择会话，或从我的设备开始投送"));
      info.append(el("p","meta","选择会话后查看对端信息"));
      renderNoticeStrip();
      return;
    }
    const pres = objectPresentation(active);
    if (infoTitleNode) infoTitleNode.textContent = isGroupConversation(active) ? "群聊信息" : "会话信息";
    applyAvatar(ui("thread-icon"), pres, 43);
    ui("thread-name").textContent = pres.title;
    ui("thread-summary").textContent = pres.status;
    ui("read-local").hidden = !active.unread_count;
    const historyMessages = Array.isArray(active.messages) ? active.messages : [];
    renderInfoPanel(active, pres, info, historyMessages);
    if (!historyMessages.length) history.append(el("div", "welcome", "输入内容，确认目标后发送"));
    let lastDay = "";
    historyMessages.forEach(function (m) {
      const key = dayKey(m.created_ms);
      if (key !== lastDay) {
        lastDay = key;
        history.append(el("div", "timeline-day", dayLabel(m.created_ms)));
      }
      history.append(renderMessageRow(m, pres));
    });
    if (opts.scrollToBottom || opts.initial) {
      history.scrollTop = history.scrollHeight;
    } else if (anchor && restoreTimelineAnchor(history, anchor)) {
      // anchor restored
    } else if (atBottomBefore) {
      history.scrollTop = history.scrollHeight;
    } else {
      history.scrollTop = previousScrollTop;
    }
    renderNoticeStrip();
  }
  function applyQuickFilter() {
    const query = quickFilter.value.trim().toLowerCase();
    inboxEl.replaceChildren();
    threads.forEach(function (c) {
      const pres = objectPresentation(c);
      const list = endpoints(c);
      const haystack = (pres.title + " " + c.conversation_id + " " + list.map(function (d) { return d.endpoint_id; }).join(" ") + " " + ownerDevices(c).map(function (d) { return d.endpoint_id; }).join(" ")).toLowerCase();
      if (!haystack.includes(query)) return;
      const row = el("button", threadKey() === c.conversation_id ? "thread selected" : "thread");
      row.setAttribute("data-conversation-id", c.conversation_id);
      const body = el("span");
      const last = c.last_message || (c.messages && c.messages.length ? c.messages[c.messages.length - 1] : null);
      body.append(el("strong", "", pres.title), el("small", "", listPreviewText(c, pres)));
      const meta = el("small", "", last && last.created_ms ? formatShortTime(last.created_ms) : "");
      if (c.unread_count) meta.append(el("b", "badge", String(c.unread_count)));
      row.append(avatarNode(pres, 45), body, meta);
      row.addEventListener("click", function () { selectThread(c); });
      inboxEl.append(row);
    });
    if (!inboxEl.children.length) inboxEl.append(el("div", "empty", query ? "没有匹配的会话" : "暂无会话"));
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
    directoryDevices = Array.isArray(next) ? next : [];
    devices = next.filter(d=>d.state === "Active" && !d.expired);
    ui("device-count").textContent = devices.length+" 个有效绑定 · 快速投送";
    renderDevicesWorkspace();
    ui("targets").replaceChildren();
    devices.forEach(d => ui("targets").append(deviceButton(d)));
    if (!devices.length) ui("targets").append(el("p","meta","暂无有效绑定，请先连接与配对"));
    if (!active) target(null);
    if (active) {
      const list = endpoints(active);
      if (list.length !== 1 || ui("send-target-endpoint").value !== list[0].endpoint_id)
        target(list.length === 1 ? list[0] : null);
    }
    drawThread({ preserveAnchor: true });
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
  var chooseTargetButton = document.getElementById("choose-target");
  if (chooseTargetButton) chooseTargetButton.addEventListener("click", () => openOptions("targets"));
  click("configure",()=>openOptions("advanced"));
  click("open-relay",()=>openOptions("relay-tools"));
  click("open-files-tool",()=>showPage("files"));
  click("close-options",closeOptions);
  click("back-to-list",()=>ui("app").setAttribute("data-chat","list"));
  click("read-local",()=>markInboxRead(active));
  click("toggle-info", function () { setInfoPanel(!isInfoPanelVisible(), false); });
  click("info-close", function () { setInfoPanel(false, true); });
  var noticeStripButton = document.getElementById("notice-strip");
  if (noticeStripButton) noticeStripButton.addEventListener("click", function () {
    openNoticeDialog(noticeStripButton.getAttribute("data-notice-id"), noticeStripButton);
  });
  click("add-device", showCreateDialog);
  Object.entries({devices:"devices",files:"files",alerts:"notifications",profile:"profile"}).forEach(([key,page]) => {
    var button = document.getElementById("open-" + key);
    if (button) button.addEventListener("click", function () {
      if (key === "devices") showDevices("list");
      else showPage(page);
    });
  });
  var devicesSource = "nav";
  var devicesSourceLabels = { nav: "侧栏", list: "会话列表", directory: "通讯录", nearby: "附近发现", pairing: "手动配对", devices: "我的设备", profile: "个人空间", notifications: "通知中心", settings: "偏好设置" };
  var deviceMainTab = "devices";
  var deviceAdvancedCurrent = "runtime";
  var relayRecordsCache = [];
  var directoryLoadSeq = 0;
  function showDevices(source, tab) {
    showPage("devices");
    devicesSource = source || "nav";
    var app = ui("app");
    if (app) app.setAttribute("data-devices-source", devicesSource);
    var sourceEl = document.getElementById("devices-source");
    if (sourceEl) sourceEl.textContent = "入口：" + (devicesSourceLabels[devicesSource] || devicesSource);
    deviceTab(tab || "devices");
    renderDevicesWorkspace();
  }
  function deviceTab(key) {
    if (key === "connect" || key === "runtime" || key === "flows") { openDevicesAdvanced(key); return; }
    if (["devices", "records", "files", "sync"].indexOf(key) < 0) key = "devices";
    deviceMainTab = key;
    const advanced = document.getElementById("devices-advanced");
    if (advanced) advanced.hidden = true;
    const advancedToggle = document.getElementById("devices-advanced-toggle");
    if (advancedToggle) advancedToggle.setAttribute("aria-expanded", "false");
    deviceAdvancedCurrent = "runtime";
    ["devices", "records", "files", "sync"].forEach(function (k) {
      var panel = document.getElementById("device-tab-" + k);
      if (panel) panel.hidden = k !== key;
      var tab = document.getElementById("tab-" + k);
      if (tab) {
        tab.className = k === key ? "cur" : "";
        tab.setAttribute("aria-selected", String(k === key));
      }
    });
    if (key === "records") renderDevicesRelayViews();
    if (key === "files") renderDevicesFiles();
  }
  function openDevicesAdvanced(key) {
    var panel = document.getElementById("devices-advanced");
    if (panel) panel.hidden = false;
    var toggle = document.getElementById("devices-advanced-toggle");
    if (toggle) toggle.setAttribute("aria-expanded", "true");
    deviceAdvancedTab(key || deviceAdvancedCurrent || "runtime");
  }
  function closeDevicesAdvanced() {
    var panel = document.getElementById("devices-advanced");
    if (panel) panel.hidden = true;
    var toggle = document.getElementById("devices-advanced-toggle");
    if (toggle) {
      toggle.setAttribute("aria-expanded", "false");
      if (typeof toggle.focus === "function") toggle.focus({ preventScroll: true });
    }
  }
  function deviceAdvancedTab(key) {
    if (["runtime", "connect", "flows"].indexOf(key) < 0) key = "runtime";
    deviceAdvancedCurrent = key;
    ["runtime", "connect", "flows"].forEach(function (k) {
      var panel = document.getElementById("device-" + k);
      if (panel) panel.hidden = k !== key;
      var tab = document.getElementById("adv-tab-" + k);
      if (tab) {
        tab.className = k === key ? "chip active" : "chip";
        tab.setAttribute("aria-pressed", String(k === key));
      }
    });
  }
  function bindingStateLabel(device) {
    if (!device) return "设备状态未知";
    if (device.expired || device.state === "Expired" || device.state === "expired") return "绑定已过期";
    if (device.state === "Pending" || device.state === "pending") return "待确认";
    if (device.state === "Active" || device.state === "active") return "已验证 · 在线状态未知";
    return "设备状态未知";
  }
  function deviceRowTitle(device) {
    if (device && device.name) return device.name + "（名称未验证）";
    if (device && device.endpoint_id) return "设备 " + device.endpoint_id.slice(0, 8);
    return "未命名设备";
  }
  function relayStateLabel(state) {
    return ({ pending_confirmation: "待复制", copied: "已复制", ignored: "已忽略", expired: "已过期", delivered: "已投送", delivered_pending: "已发送", failed: "失败", sent: "已发送" })[String(state || "")] || String(state || "状态未知");
  }
  function relayKindLabel(kind) {
    return ({ text: "文本", link: "链接", command: "命令" })[String(kind || "")] || String(kind || "未知");
  }
  function relayClassLabel(text) {
    const value = String(text || "");
    if (/^https?:\/\/\S+$/i.test(value)) return "网址";
    if (/^(git|docker|npm|pip|cargo|python|cd|ls|ssh|curl|node|sudo|echo)\s/.test(value)) return "命令";
    if (value.includes("\n")) return "多行文本";
    return "文本";
  }
  function renderVerifiedDevices() {
    const picker = document.getElementById("device-picker");
    const count = document.getElementById("devices-verified-count");
    const activeCount = directoryDevices.filter(function (d) { return d && d.state === "Active" && !d.expired; }).length;
    if (count) count.textContent = activeCount + " 台已验证";
    if (!picker) return;
    picker.replaceChildren();
    if (!directoryDevices.length) {
      picker.append(el("div", "empty", "暂无已验证设备绑定 · 请通过添加设备完成配对或显式信任"));
      return;
    }
    directoryDevices.forEach(function (d) {
      const active = d.state === "Active" && !d.expired;
      const stateLabel = bindingStateLabel(d);
      const row = el("div", "device-row" + (active ? " verified" : d.expired ? " expired" : " pending"));
      row.setAttribute("data-endpoint-id", d.endpoint_id || "");
      row.setAttribute("data-state", d.state || "");
      const icon = el("span", "device-row-icon");
      icon.append(svgIcon(active ? "MonitorSmartphone" : "Monitor", 20));
      const body = el("span", "a");
      body.append(el("strong", "", deviceRowTitle(d)), el("small", "", stateLabel + " · 端点 " + String(d.endpoint_id || "").slice(0, 8)));
      const send = el("button", "device-row-send", "投送");
      send.type = "button";
      if (!active) {
        send.disabled = true;
        send.title = stateLabel + "，不可投送";
      } else {
        send.addEventListener("click", function () { openQuickSend({ target: d.endpoint_id, returnFocus: send }); });
      }
      row.append(icon, body, send);
      picker.append(row);
    });
  }
  function renderDevicesRecentRelay() {
    const recent = document.getElementById("devices-recent-relay");
    if (!recent) return;
    recent.replaceChildren();
    if (!relayRecordsCache.length) {
      recent.append(el("div", "empty", "暂无接力记录"));
      return;
    }
    const record = relayRecordsCache[0];
    const row = el("div", "recent-relay-row");
    const icon = el("span", "relay-row-icon " + (record.direction === "incoming" ? "incoming" : "outgoing"));
    icon.append(svgIcon(record.direction === "incoming" ? "ArrowDown" : "ArrowUp", 18));
    const body = el("span", "a");
    const directionLabel = record.direction === "incoming" ? "来自对端" : "发往对端";
    body.append(el("strong", "", directionLabel + " · " + relayKindLabel(record.relay_kind)), el("small", "", String(record.text || "").slice(0, 80) + (String(record.text || "").length > 80 ? "…" : "")));
    row.append(icon, body, el("span", "relay-tag " + (record.expired ? "expired" : String(record.state || "") === "copied" ? "copied" : String(record.state || "") === "ignored" ? "ignored" : ""), relayStateLabel(record.state)));
    recent.append(row);
  }
  function renderDevicesRelayViews() {
    renderDevicesRecentRelay();
    const list = document.getElementById("devices-records");
    const status = document.getElementById("devices-records-status");
    if (!list) return;
    list.replaceChildren();
    if (status) status.textContent = relayRecordsCache.length ? ("共 " + relayRecordsCache.length + " 条 · 待核对 " + relayRecordsCache.filter(function (r) { return r.requires_explicit_action; }).length + " 条") : "";
    if (!relayRecordsCache.length) {
      list.append(el("div", "empty", "暂无接力记录"));
      return;
    }
    relayRecordsCache.forEach(function (record) {
      const row = el("button", "relay-record-row" + (record.expired ? " expired" : ""));
      row.type = "button";
      row.setAttribute("data-message-id", record.message_id);
      row.setAttribute("data-direction", record.direction || "");
      const icon = el("span", "relay-row-icon " + (record.direction === "incoming" ? "incoming" : "outgoing"));
      icon.append(svgIcon(record.direction === "incoming" ? "ArrowDown" : "ArrowUp", 18));
      const body = el("span", "a");
      const fromLabel = (record.direction === "incoming" ? "来自对端" : "发往对端") + " · " + relayKindLabel(record.relay_kind);
      const text = String(record.text || "");
      body.append(el("strong", "", fromLabel), el("small", "", relayClassLabel(text) + " · " + text.length + " 字符 · " + text.slice(0, 48) + (text.length > 48 ? "…" : "")));
      row.append(icon, body, el("span", "relay-tag " + (record.expired ? "expired" : String(record.state || "") === "copied" ? "copied" : String(record.state || "") === "ignored" ? "ignored" : ""), relayStateLabel(record.state)));
      row.addEventListener("click", function () { openRelayReceiveDialog(record, row); });
      list.append(row);
    });
  }
  function renderDevicesFiles() {
    const list = document.getElementById("devices-files");
    if (!list) return;
    list.replaceChildren();
    const items = Array.from(fileTasks.values());
    if (!items.length) {
      list.append(el("div", "empty", "暂无文件任务 · 可前往文件中心选择发送文件"));
      return;
    }
    items.forEach(function (item) {
      const row = el("button", "device-file-row");
      row.type = "button";
      row.setAttribute("data-transfer-id", item.transfer_id);
      const icon = el("span", "device-file-icon");
      icon.append(svgIcon("FileText", 20));
      const body = el("span", "a");
      body.append(el("strong", "", "文件名待获取"), el("small", "", formatBytes(item.total_bytes) + " · " + transferStateLabel(item.state) + " · " + (item.file_count || 0) + " 个文件"));
      row.append(icon, body, svgIcon("ChevronRight", 16));
      row.addEventListener("click", function () { openFileTask(item.transfer_id); });
      list.append(row);
    });
  }
  function renderDevicesWorkspace() {
    renderVerifiedDevices();
    renderDevicesRecentRelay();
    renderDevicesRelayViews();
    renderDevicesFiles();
  }

  // —— 通讯录 ——
  function directoryKnownContacts() {
    const map = new Map();
    const localDomain = ui("send-local-domain") ? ui("send-local-domain").value.trim().toLowerCase() : "";
    const localPeer = ui("send-local-peer") ? ui("send-local-peer").value.trim().toLowerCase() : "";
    Array.from(threadCache.values()).forEach(function (c) {
      if (!c || c.kind === "group" || c.kind === "assistant") return;
      const pres = objectPresentation(c);
      if (pres.kind !== "contact") return;
      const participants = c.detail && Array.isArray(c.detail.participants) ? c.detail.participants : (Array.isArray(c.participants) ? c.participants : []);
      const remote = participants.find(function (p) {
        if (!p) return false;
        if (localDomain && localPeer && p.domain_id && p.peer_id && String(p.domain_id).toLowerCase() === localDomain && String(p.peer_id).toLowerCase() === localPeer) return false;
        return typeof p.display_name === "string" && p.display_name.trim().length > 0;
      }) || null;
      if (!remote) return;
      const key = remote.domain_id + ":" + remote.peer_id;
      if (map.has(key)) return;
      map.set(key, { key: key, conversation: c, profile: remote, title: remote.display_name.trim(), avatar: pres });
    });
    return Array.from(map.values());
  }
  function directoryKnownGroups() {
    const out = [];
    const seen = new Set();
    Array.from(threadCache.values()).forEach(function (c) {
      if (!c || c.kind !== "group" || seen.has(c.conversation_id)) return;
      seen.add(c.conversation_id);
      out.push({ conversation: c, title: objectPresentation(c).title });
    });
    return out;
  }
  function directoryKnownAssistants() {
    const out = [];
    const seen = new Set();
    Array.from(threadCache.values()).forEach(function (c) {
      if (!c || c.kind !== "assistant" || seen.has(c.conversation_id)) return;
      seen.add(c.conversation_id);
      out.push({ conversation: c, title: objectPresentation(c).title });
    });
    return out;
  }
  function updateDirectoryDescriptions() {
    const contacts = directoryKnownContacts();
    const groups = directoryKnownGroups();
    const assistants = directoryKnownAssistants();
    const setDesc = function (id, text) {
      const node = document.getElementById(id);
      if (node) node.textContent = text;
    };
    setDesc("dir-devices-desc", directoryDevices.length + " 台已验证绑定 · 设备接力与传输记录");
    setDesc("dir-people-desc", (contacts.length ? "常用 " + contacts.length + " 位" : "暂无常用") + " · 完整联系人目录未接入（已有备注不算完整目录）");
    setDesc("dir-groups-desc", (groups.length ? groups.length + " 个已有会话" : "暂无已有会话") + " · 群组目录未接入");
    setDesc("dir-bots-desc", (assistants.length ? assistants.length + " 个本机助手会话" : "本机助手草稿") + " · 完整目录未接入");
    setDesc("dir-apps-desc", "应用与服务目录未接入");
    setDesc("dir-nearby-desc", "临时发现 · 尚未验证");
  }
  function directoryContactOpen(conversation) {
    closeDialog(false);
    showPage("messages");
    ui("app").setAttribute("data-chat", "open");
    selectThread(conversation);
  }
  function directoryEntryButton(pres, title, subtitle, onClick) {
    const button = el("button", "entry");
    button.type = "button";
    button.append(avatarNode(pres, 36));
    const body = el("div", "a");
    body.append(el("div", "", title));
    if (subtitle) body.append(el("span", "sub", subtitle));
    button.append(body);
    const arrow = svgIcon("ChevronRight", 16);
    arrow.setAttribute("class", "entry-chevron");
    button.append(arrow);
    button.addEventListener("click", onClick);
    return button;
  }
  function openDirectoryCategoryDialog(key) {
    const titles = { people: "联系人", groups: "群组", bots: "智能助手", apps: "应用与服务" };
    openDialog({
      title: titles[key] || "通讯录",
      returnFocus: document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) {
        if (key === "people") {
          body.append(el("p", "meta", "完整联系人目录未接入；以下为已有会话与本地备注对象，已有备注不代表完整目录。"));
          const contacts = directoryKnownContacts();
          if (!contacts.length) body.append(el("div", "empty", "暂无已知联系人"));
          contacts.forEach(function (entry) {
            const pres = profilePresentation(entry.profile, entry.key);
            body.append(directoryEntryButton(pres, entry.title, "本地备注 · 名称未验证", function () { directoryContactOpen(entry.conversation); }));
          });
          return;
        }
        if (key === "groups") {
          body.append(el("p", "meta", "群组目录未接入；以下为已有群会话对象。"));
          const groups = directoryKnownGroups();
          if (!groups.length) body.append(el("div", "empty", "暂无已有群会话"));
          groups.forEach(function (entry) {
            const pres = objectPresentation(entry.conversation);
            body.append(directoryEntryButton(pres, entry.title, pres.status + " · 群组目录未接入", function () { directoryContactOpen(entry.conversation); }));
          });
          return;
        }
        if (key === "bots") {
          body.append(el("p", "meta", "助手目录未接入；当前显示已有本机助手会话与草稿入口。"));
          const assistants = directoryKnownAssistants();
          if (!assistants.length) {
            body.append(directoryEntryButton({ kind: "assistant", title: "本机助手", initials: "助", icon: "Bot" }, "本机助手草稿", "前往“我的”页查看本机草稿", function () { closeDialog(false); showPage("profile"); }));
          } else {
            assistants.forEach(function (entry) {
              const pres = objectPresentation(entry.conversation);
              body.append(directoryEntryButton(pres, entry.title, "本机助手 · 仅本地草稿 · 目录未接入", function () { directoryContactOpen(entry.conversation); }));
            });
          }
          return;
        }
        body.append(el("div", "empty", "应用与服务目录未接入"));
        body.append(el("p", "meta", "不展示未接入的虚构服务或模拟授权。"));
      },
    });
  }
  function selectDirectory(key) {
    if (key === "devices") { showDevices("directory"); return; }
    if (key === "nearby") {
      var panel = document.getElementById("nearby-panel");
      if (panel) panel.hidden = false;
      if (nearbyList) nearbyList.hidden = false;
      scanNearby();
      return;
    }
    openDirectoryCategoryDialog(key);
  }
  var nearbyLastScan = null;
  var nearbyScanSeq = 0;
  var nearbyExpiryTimer = null;
  function renderNearbyItems(items, scanExpiresAt) {
    nearbyList.replaceChildren();
    if (!items.length) {
      nearbyList.append(el("div", "empty", "未发现附近设备"));
      return;
    }
    let soonest = Infinity;
    const now = Date.now();
    items.forEach(function (item) {
      const expires = Number.isFinite(Number(item.expires_at_ms)) ? Number(item.expires_at_ms) : scanExpiresAt;
      const expired = Number.isFinite(expires) && now > expires;
      if (Number.isFinite(expires) && expires > now && expires < soonest) soonest = expires;
      const card = el("div", "nearby-item" + (expired ? " expired" : ""));
      card.setAttribute("data-address", item.address || "");
      card.setAttribute("data-expired", String(expired));
      const head = el("div", "nearby-item-head");
      head.append(el("strong", "", item.alias || "未命名设备"));
      head.append(el("span", "nearby-badge" + (expired ? " expired" : ""), expired ? "已过期" : "临时发现 · 未验证"));
      card.append(head);
      card.append(el("div", "meta", "地址 " + item.address));
      card.append(el("div", "meta", "实例 " + item.instance_id));
      card.append(el("div", "meta", expired ? "发现已过期 · 请重新扫描，未验证设备不会自动信任" : "临时发现 · 尚未验证 · 不会自动信任"));
      const actions = el("div", "nearby-actions");
      const fill = el("button", "nearby-fill", "填入文件发送地址");
      fill.type = "button";
      if (expired) {
        fill.disabled = true;
        fill.title = "发现已过期，请重新扫描";
      } else {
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
      }
      const verify = el("button", "nearby-verify", "核验并手动配对");
      verify.type = "button";
      if (expired) {
        verify.disabled = true;
        verify.title = "发现已过期，请重新扫描";
      } else {
        verify.addEventListener("click", function () {
          showDevices("nearby");
          openDevicesAdvanced("connect");
          var code = document.getElementById("connect-code");
          if (code && typeof code.focus === "function") code.focus({ preventScroll: true });
        });
      }
      actions.append(fill, verify);
      card.append(actions);
      nearbyList.append(card);
    });
    if (nearbyExpiryTimer && typeof clearTimeout === "function") clearTimeout(nearbyExpiryTimer);
    if (Number.isFinite(soonest) && typeof window !== "undefined" && window && typeof window.setTimeout === "function" && typeof clearTimeout === "function") {
      const delay = Math.max(250, Math.min(60000, soonest - now + 30));
      nearbyExpiryTimer = window.setTimeout(function () {
        if (nearbyLastScan) renderNearbyItems(nearbyLastScan.items, nearbyLastScan.expiresAt);
      }, delay);
    }
  }
  async function scanNearby() {
    const seq = ++nearbyScanSeq;
    if (nearbyExpiryTimer && typeof clearTimeout === "function") { clearTimeout(nearbyExpiryTimer); nearbyExpiryTimer = null; }
    nearbyStatus.className = "";
    nearbyStatus.textContent = "扫描中…";
    nearbyList.hidden = false;
    nearbyList.replaceChildren();
    if (nearbyScan) nearbyScan.disabled = true;
    try {
      var response = await fetch("/api/v1/nearby/scan", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: "{}",
      });
      var data = await response.json().catch(function () { return null; });
      if (seq !== nearbyScanSeq) return;
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      var items = Array.isArray(data.items) ? data.items : [];
      var scanExpiresAt = Date.now() + 60000;
      nearbyLastScan = { items: items, expiresAt: scanExpiresAt };
      renderNearbyItems(items, scanExpiresAt);
      var expiredCount = items.filter(function (item) { return Number.isFinite(Number(item.expires_at_ms)) && Number(item.expires_at_ms) < Date.now(); }).length;
      nearbyStatus.textContent = "发现 " + items.length + " 台附近设备" + (expiredCount ? "（其中 " + expiredCount + " 台已过期）" : "") + " · 尚未验证，不会自动信任";
      if (nearbyScan) { nearbyScan.disabled = false; nearbyScan.textContent = "重新扫描"; }
    } catch (error) {
      if (seq !== nearbyScanSeq) return;
      nearbyLastScan = null;
      nearbyList.replaceChildren();
      nearbyStatus.className = "error";
      nearbyStatus.textContent = "扫描失败：" + (error && error.message ? error.message : "未知错误");
      if (nearbyScan) { nearbyScan.disabled = false; nearbyScan.textContent = "重试扫描"; }
    }
  }
  function initDirectoryCategories() {
    if (nearbyScan) nearbyScan.addEventListener("click", scanNearby);
    const retryButton = document.getElementById("directory-retry");
    if (retryButton) retryButton.addEventListener("click", function () { loadDirectory(); });
    const specs = [
      ["dir-devices", "devices", "MonitorSmartphone"],
      ["dir-people", "people", "UserRound"],
      ["dir-groups", "groups", "Users"],
      ["dir-bots", "bots", "Bot"],
      ["dir-apps", "apps", "Box"],
      ["dir-nearby", "nearby", "Radio"],
    ];
    specs.forEach(function (spec) {
      const button = document.getElementById(spec[0]);
      if (!button) return;
      button.addEventListener("click", function () { selectDirectory(spec[1]); });
      if (typeof button.querySelector === "function") {
        const tile = button.querySelector(".dir-tile");
        if (tile && !tile.firstChild) tile.append(svgIcon(spec[2], 22));
        const chevron = button.querySelector(".dir-chevron");
        if (chevron && !chevron.firstChild) chevron.append(svgIcon("ChevronRight", 16));
      }
    });
  }
  function renderDirectoryOverview() {
    updateDirectoryDescriptions();
    const list = document.getElementById("dir-common-list");
    const empty = document.getElementById("dir-common-empty");
    if (!list) return;
    list.replaceChildren();
    const contacts = directoryKnownContacts();
    if (!contacts.length) {
      if (empty) empty.hidden = false;
      return;
    }
    if (empty) empty.hidden = true;
    contacts.forEach(function (entry) {
      const pres = profilePresentation(entry.profile, entry.key);
      const row = el("button", "dir-contact-row");
      row.type = "button";
      row.setAttribute("data-domain-id", entry.profile.domain_id || "");
      row.setAttribute("data-peer-id", entry.profile.peer_id || "");
      const body = el("span", "a");
      body.append(el("strong", "", entry.title), el("small", "", "已有会话 · 本地备注 / 名称未验证"));
      row.append(avatarNode(pres, 36), body, svgIcon("ChevronRight", 16));
      row.addEventListener("click", function () { directoryContactOpen(entry.conversation); });
      list.append(row);
    });
  }
  function initDevicesWorkspace() {
    ["devices", "records", "files", "sync"].forEach(function (k) { click("tab-" + k, function () { deviceTab(k); }); });
    ["runtime", "connect", "flows"].forEach(function (k) { click("adv-tab-" + k, function () { deviceAdvancedTab(k); }); });
    click("devices-all-records", function () { deviceTab("records"); });
    click("devices-open-files", function () { showPage("files"); });
    click("devices-add-device", function () { showAddDeviceDialog(); });
    click("devices-advanced-toggle", function () { openDevicesAdvanced("runtime"); });
    click("devices-advanced-close", closeDevicesAdvanced);
    click("review-relay", function () { openOptions("relay-tools"); });
  }

  // —— 快速投送（编辑 → 选目标 → 预览 → 确认 → 结果） ——
  var quickSendState = null;
  var quickSendDraftText = "";
  function quickSendClassify(text) {
    const value = String(text || "");
    let kind = "text";
    let label = "文本";
    if (/^https?:\/\/\S+$/i.test(value)) { kind = "link"; label = "网址"; }
    else if (/^(git|docker|npm|pip|cargo|python|cd|ls|ssh|curl|node|sudo|echo)\s/.test(value)) { kind = "command"; label = "命令"; }
    const suspicious = /[\u200b-\u200f\u202a-\u202e\u2066-\u2069]|password=|token=|PRIVATE KEY/i.test(value);
    return { kind: kind, label: label, suspicious: suspicious };
  }
  async function fetchDirectoryData() {
    var response = await fetch("/api/v1/directory", { cache: "no-store", headers: { "X-Asend-Token": token } });
    var data = await response.json().catch(function () { return null; });
    if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
    return data;
  }
  function quickSendFocus(id) {
    var node = document.getElementById(id);
    if (node && typeof node.focus === "function") node.focus({ preventScroll: true });
  }
  function quickSendTargetValid() {
    if (!quickSendState) return false;
    const target = quickSendState.devices.find(function (d) { return d && d.endpoint_id === quickSendState.target; });
    return !!(target && target.state === "Active" && !target.expired);
  }
  function quickSendNextValid() {
    if (!quickSendState) return false;
    return !!(quickSendState.text.trim() && quickSendTargetValid() && quickSendState.localDomain.trim() && quickSendState.localPeer.trim() && quickSendState.addr.trim());
  }
  function openQuickSend(options) {
    const opts = options || {};
    const opener = opts.returnFocus || document.activeElement;
    if (opts.text !== undefined) quickSendDraftText = opts.text;
    const start = function () {
      const activeTargets = directoryDevices.filter(function (d) { return d && d.state === "Active" && !d.expired; });
      let target = opts.target || "";
      if (!target && activeTargets.length === 1) target = activeTargets[0].endpoint_id;
      quickSendState = {
        step: "edit",
        text: quickSendDraftText,
        target: target,
        devices: directoryDevices.slice(),
        localDomain: ui("send-local-domain") ? ui("send-local-domain").value.trim() : "",
        localPeer: ui("send-local-peer") ? ui("send-local-peer").value.trim() : "",
        addr: ui("send-addr") ? ui("send-addr").value.trim() : "",
        error: "",
        status: "",
        result: null,
        busy: false,
        directoryError: "",
      };
      if (opts.step && ["edit", "target", "preview", "confirm", "result"].indexOf(opts.step) >= 0) quickSendState.step = opts.step;
      openDialog({
        title: "快速投送",
        returnFocus: opener,
        initialFocus: function () { return document.getElementById("quick-send-text") || document.getElementById("app-dialog-close"); },
        build: function (body) { renderQuickSendBody(body); },
      });
    };
    return fetchDirectoryData().then(function (data) {
      syncDevices(data.devices);
      renderDirectoryOverview();
      start();
    }).catch(function (error) {
      quickSendState = { step: "edit", text: quickSendDraftText, target: opts.target || "", devices: directoryDevices.slice(), localDomain: "", localPeer: "", addr: "", error: "读取已验证设备失败：" + (error && error.message ? error.message : "未知错误"), status: "", result: null, busy: false };
      openDialog({ title: "快速投送", returnFocus: opener, initialFocusId: "app-dialog-close", build: function (body) { renderQuickSendBody(body); } });
      renderQuickSend();
    });
  }
  function quickSendSteps(activeKey) {
    const steps = [["edit", "编辑"], ["target", "选择目标"], ["preview", "预览"], ["confirm", "确认"], ["result", "结果"]];
    const wrap = el("div", "quick-send-steps");
    steps.forEach(function (step) {
      wrap.append(el("span", step[0] === activeKey ? "active" : "", (steps.indexOf(step) + 1) + ". " + step[1]));
    });
    return wrap;
  }
  function renderQuickSend() {
    if (!quickSendState) return;
    if (dialogTitleEl) dialogTitleEl.textContent = "快速投送";
    if (!dialogBodyEl) return;
    dialogBodyEl.replaceChildren();
    renderQuickSendBody(dialogBodyEl);
  }
  function renderQuickSendBody(body) {
    const state = quickSendState;
    if (!state) return;
    const wrapper = el("div", "quick-send-dialog-state");
    wrapper.setAttribute("data-step", state.step);
    body.append(wrapper);
    const step = state.step;
    wrapper.append(quickSendSteps(step));
    if (state.error) {
      const err = el("div", "quick-send-error", state.error);
      err.id = "quick-send-error";
      wrapper.append(err);
    }
    if (step === "edit") {
      const field = el("label", "quick-send-field", "投送内容");
      const area = el("textarea");
      area.id = "quick-send-text";
      area.rows = 4;
      area.maxLength = 4096;
      area.placeholder = "粘贴文字、链接或命令（不会读取系统剪贴板）";
      area.value = state.text;
      field.append(area);
      wrapper.append(field);
      const kind = quickSendClassify(state.text);
      const kindNode = el("div", "quick-send-kind");
      kindNode.id = "quick-send-kind";
      kindNode.textContent = "类型：" + kind.label + " · 仅作接力投送，不会自动执行命令或打开链接";
      wrapper.append(kindNode);
      if (kind.suspicious) wrapper.append(el("div", "quick-send-warning", "检测到疑似敏感信息或不可见字符，请核对后再投送。"));
      wrapper.append(el("p", "meta", "请手动粘贴内容；不读取系统剪贴板，对端收到后仍需自行核对复制。"));
      const actions = el("div", "quick-send-actions");
      const clear = el("button", "dialog-ghost", "清空内容");
      clear.type = "button";
      clear.id = "quick-send-clear";
      clear.addEventListener("click", function () {
        state.text = "";
        quickSendDraftText = "";
        renderQuickSend();
        quickSendFocus("quick-send-text");
      });
      const next = el("button", "dialog-primary", "下一步：选择目标");
      next.type = "button";
      next.id = "quick-send-next-target";
      next.disabled = !state.text.trim();
      next.addEventListener("click", function () {
        if (!state.text.trim()) return;
        state.step = "target";
        state.error = "";
        renderQuickSend();
      });
      area.addEventListener("input", function () {
        state.text = area.value;
        quickSendDraftText = area.value;
        const info = quickSendClassify(area.value);
        kindNode.textContent = "类型：" + info.label + " · 仅作接力投送，不会自动执行命令或打开链接";
        next.disabled = !area.value.trim();
      });
      actions.append(clear, next);
      wrapper.append(actions);
      return;
    }
    if (step === "target") {
      if (state.directoryError) wrapper.append(el("div", "quick-send-error", state.directoryError));
      const activeDevices = state.devices.filter(function (d) { return d && d.state === "Active" && !d.expired; });
      if (activeDevices.length === 1 && !quickSendTargetValid()) state.target = activeDevices[0].endpoint_id;
      const list = el("div", "quick-send-targets");
      list.id = "quick-send-targets";
      if (!state.devices.length) {
        list.append(el("div", "empty", "暂无有效绑定设备，请先添加设备或手动配对"));
      } else {
        state.devices.forEach(function (d) {
          const active = d.state === "Active" && !d.expired;
          const stateLabel = bindingStateLabel(d);
          const row = el("button", "quick-target-row" + (state.target === d.endpoint_id ? " selected" : ""));
          row.type = "button";
          row.setAttribute("data-endpoint-id", d.endpoint_id || "");
          row.setAttribute("data-state", d.state || "");
          row.disabled = !active;
          const icon = el("span", "device-row-icon");
          icon.append(svgIcon(active ? "MonitorSmartphone" : "Monitor", 18));
          const bodySpan = el("span", "a");
          bodySpan.append(el("strong", "", deviceRowTitle(d)), el("small", "", stateLabel + " · 端点 " + String(d.endpoint_id || "").slice(0, 8) + (active ? "" : " · 不可投送")));
          row.append(icon, bodySpan);
          if (state.target === d.endpoint_id) row.append(svgIcon("CircleCheck", 18));
          row.addEventListener("click", function () {
            if (!active) return;
            state.target = d.endpoint_id;
            state.error = "";
            renderQuickSend();
          });
          list.append(row);
        });
        if (!activeDevices.length) list.append(el("p", "meta", "暂无有效绑定可投送；请重新配对或显式信任设备"));
      }
      wrapper.append(el("div", "quick-send-summary", "投送内容：" + state.text.length + " 字符 · " + quickSendClassify(state.text).label + " · 请选择已验证目标"));
      wrapper.append(list);
      const conn = el("div", "quick-send-connection");
      const addField = function (labelText, id, value, placeholder, full) {
        const label = el("label", full ? "full" : "", labelText);
        const input = el("input");
        input.type = "text";
        input.id = id;
        input.value = value || "";
        if (placeholder) input.placeholder = placeholder;
        input.addEventListener("input", function () {
          if (id === "quick-send-local-domain") state.localDomain = input.value;
          if (id === "quick-send-local-peer") state.localPeer = input.value;
          if (id === "quick-send-addr") state.addr = input.value;
          const nextButton = document.getElementById("quick-send-next-preview");
          if (nextButton) nextButton.disabled = !quickSendNextValid();
        });
        label.append(input);
        conn.append(label);
      };
      addField("本机域 ID（运行时提供或手动填写）", "quick-send-local-domain", state.localDomain, "32位十六进制");
      addField("本机 Peer ID", "quick-send-local-peer", state.localPeer, "32位十六进制");
      addField("对端接力地址 host:port", "quick-send-addr", state.addr, "127.0.0.1:49311", true);
      wrapper.append(conn);
      wrapper.append(el("p", "meta", "连接参数需与对端运行时一致；不会自动信任目标，确认前会重新核对绑定是否仍有效。"));
      const actions = el("div", "quick-send-actions");
      const back = el("button", "dialog-ghost", "返回编辑");
      back.type = "button";
      back.id = "quick-send-back-edit";
      back.addEventListener("click", function () { state.step = "edit"; state.error = ""; renderQuickSend(); quickSendFocus("quick-send-text"); });
      const next = el("button", "dialog-primary", "下一步：预览投送");
      next.type = "button";
      next.id = "quick-send-next-preview";
      next.disabled = !quickSendNextValid();
      next.addEventListener("click", function () {
        if (!quickSendNextValid()) return;
        state.step = "preview";
        state.error = "";
        renderQuickSend();
      });
      actions.append(back, next);
      wrapper.append(actions);
      return;
    }
    if (step === "preview") {
      const target = state.devices.find(function (d) { return d && d.endpoint_id === state.target; }) || null;
      const kind = quickSendClassify(state.text);
      const previewBox = el("div", "quick-send-preview-box");
      previewBox.id = "quick-send-preview";
      previewBox.append(el("div", "quick-send-summary", "目标：" + (target ? deviceRowTitle(target) + " · " + bindingStateLabel(target) + " · 端点 " + target.endpoint_id.slice(0, 8) : "未选择") + " · " + state.text.length + " 字符"));
      const kindNode = el("div", "quick-send-kind");
      kindNode.id = "quick-send-kind";
      kindNode.textContent = "类型：" + kind.label + " · " + relayClassLabel(state.text) + " · 请检查敏感内容和换行";
      previewBox.append(kindNode);
      if (kind.suspicious) previewBox.append(el("div", "quick-send-warning", "检测到疑似敏感信息或不可见字符，请返回修改或确认无误后再投送。"));
      previewBox.append(el("pre", "quick-send-preview", state.text));
      wrapper.append(previewBox);
      wrapper.append(el("p", "meta", "仅投送文本；不会执行命令、打开链接或自动写入对端剪贴板。"));
      const actions = el("div", "quick-send-actions");
      const back = el("button", "dialog-ghost", "选择目标");
      back.type = "button";
      back.id = "quick-send-back-target";
      back.addEventListener("click", function () { state.step = "target"; state.error = ""; renderQuickSend(); });
      const next = el("button", "dialog-primary", "下一步：确认投送");
      next.type = "button";
      next.id = "quick-send-next-confirm";
      next.addEventListener("click", function () { state.step = "confirm"; state.error = ""; renderQuickSend(); });
      actions.append(back, next);
      wrapper.append(actions);
      return;
    }
    if (step === "confirm") {
      const target = state.devices.find(function (d) { return d && d.endpoint_id === state.target; }) || null;
      const kind = quickSendClassify(state.text);
      wrapper.append(el("div", "quick-send-summary", "目标：" + (target ? deviceRowTitle(target) + " · " + bindingStateLabel(target) + " · 端点 " + target.endpoint_id.slice(0, 8) : "未选择") + " · 类型 " + kind.label + " · " + state.text.length + " 字符"));
      const pre = el("pre", "quick-send-preview", state.text);
      wrapper.append(pre);
      wrapper.append(el("p", "meta", "确认后将向该设备发送接力；对端收到后仍需自行核对并显式复制，不会自动执行命令或打开链接。"));
      const actions = el("div", "quick-send-actions");
      const backPreview = el("button", "dialog-ghost", "返回预览");
      backPreview.type = "button";
      backPreview.id = "quick-send-back-preview";
      backPreview.disabled = !!state.busy;
      backPreview.addEventListener("click", function () { state.step = "preview"; state.error = ""; renderQuickSend(); });
      const backEdit = el("button", "dialog-ghost", "返回编辑");
      backEdit.type = "button";
      backEdit.id = "quick-send-back-edit";
      backEdit.disabled = !!state.busy;
      backEdit.addEventListener("click", function () { state.step = "edit"; state.error = ""; renderQuickSend(); quickSendFocus("quick-send-text"); });
      const confirm = el("button", "dialog-primary", state.busy ? "发送中…" : "确认发送");
      confirm.type = "button";
      confirm.id = "quick-send-confirm";
      confirm.disabled = !!state.busy;
      confirm.addEventListener("click", function () { confirmQuickSend(); });
      actions.append(backPreview, backEdit, confirm);
      wrapper.append(actions);
      const status = el("div", "quick-send-status", state.status || "");
      status.id = "quick-send-status";
      status.setAttribute("role", "status");
      wrapper.append(status);
      return;
    }
    if (step === "result") {
      const target = state.devices.find(function (d) { return d && d.endpoint_id === state.target; }) || null;
      const result = state.result || {};
      const resultBox = el("div", "quick-send-result");
      const icon = el("span", "quick-send-result-icon");
      icon.append(svgIcon("CircleCheck", 22));
      const copy = el("div", "a");
      copy.append(el("strong", "", relayStateLabel(result.state || "delivered")), el("span", "sub", "对端仍需自行核对后复制；不会自动执行命令或打开链接"));
      resultBox.append(icon, copy);
      wrapper.append(resultBox);
      wrapper.append(el("div", "quick-send-summary", "目标：" + (target ? deviceRowTitle(target) + " · 端点 " + target.endpoint_id.slice(0, 8) : "已发送") + " · " + state.text.length + " 字符 · 接力 ID " + String(result.message_id || "待核实").slice(0, 8)));
      const actions = el("div", "quick-send-actions");
      const records = el("button", "dialog-ghost", "查看接力记录");
      records.type = "button";
      records.id = "quick-send-view-records";
      records.addEventListener("click", function () { closeDialog(false); showDevices("devices"); deviceTab("records"); });
      const done = el("button", "dialog-primary", "完成");
      done.type = "button";
      done.id = "quick-send-done";
      done.addEventListener("click", function () { quickSendState = null; closeDialog(true); });
      actions.append(records, done);
      wrapper.append(actions);
      return;
    }
  }
  async function confirmQuickSend() {
    if (!quickSendState || quickSendState.busy) return;
    const state = quickSendState;
    if (!state.text.trim()) { state.step = "edit"; state.error = "请先填写投送内容"; renderQuickSend(); return; }
    state.busy = true;
    state.error = "";
    state.status = "核对目标绑定中…";
    renderQuickSend();
    try {
      const latest = await fetchDirectoryData();
      syncDevices(latest.devices);
      renderDirectoryOverview();
      state.devices = directoryDevices.slice();
      const target = state.devices.find(function (d) { return d && d.endpoint_id === state.target; });
      const active = target && target.state === "Active" && !target.expired;
      if (!active) {
        state.busy = false;
        state.status = "";
        state.error = "目标已失效或已撤销，未发送；请重新选择有效设备";
        renderQuickSend();
        return;
      }
      state.status = "发送中…";
      renderQuickSend();
      const kind = quickSendClassify(state.text);
      const response = await fetch("/api/v1/relay/send", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({
          operation_id: newOperationId(),
          local_domain: state.localDomain.trim(),
          local_peer: state.localPeer.trim(),
          addr: state.addr.trim(),
          target_domain: target.domain_id,
          target_peer: target.peer_id,
          target_endpoint: target.endpoint_id,
          delivery: 3,
          relay_kind: kind.kind,
          text: state.text,
        }),
      });
      const data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      state.busy = false;
      state.status = "";
      state.error = "";
      state.result = data && data.record ? data.record : { state: "delivered" };
      state.step = "result";
      quickSendDraftText = "";
      await loadRelay();
      await fetchDirectoryData().then(function (latestData) { syncDevices(latestData.devices); renderDirectoryOverview(); }).catch(function () {});
      renderQuickSend();
    } catch (error) {
      state.busy = false;
      state.status = "";
      state.error = "发送失败：" + (error && error.message ? error.message : "未知错误") + "；内容已保留，可重试";
      renderQuickSend();
    }
  }
  // —— 接力接收（核对 → 显式复制 / 忽略） ——
  var relayReceiveState = null;
  function openRelayReceiveDialog(record, opener) {
    relayReceiveState = { record: record, error: "", status: "", busy: false };
    openDialog({
      title: "接力详情",
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) { renderRelayReceive(body); },
    });
  }
  function renderRelayReceive(bodyTarget) {
    if (!relayReceiveState) return;
    const body = bodyTarget || dialogBodyEl;
    if (!body) return;
    body.replaceChildren();
    const state = relayReceiveState;
    const record = state.record || {};
    const wrap = el("div", "quick-send-dialog-state relay-receive-dialog");
    wrap.setAttribute("data-message-id", record.message_id || "");
    const meta = el("div", "relay-receive-meta");
    meta.textContent = (record.direction === "incoming" ? "来自对端" : "发往对端") + " · " + relayKindLabel(record.relay_kind) + " · " + relayClassLabel(record.text) + " · " + String(record.text || "").length + " 字符 · " + relayStateLabel(record.state);
    wrap.append(meta);
    const pre = el("pre", "relay-receive-text", String(record.text || ""));
    pre.id = "relay-receive-text";
    wrap.append(pre);
    wrap.append(el("p", "meta", "请核对内容；仅在点击复制后写入本机剪贴板，不会执行命令、不会自动打开链接。"));
    const pending = record.state === "pending_confirmation" && record.requires_explicit_action !== false && !record.expired;
    const status = el("div", state.error ? "relay-receive-error" : "relay-receive-status", state.error || state.status || (pending ? "待核对：请选择复制或忽略" : ""));
    status.id = "relay-receive-status";
    status.setAttribute("role", "status");
    wrap.append(status);
    const actions = el("div", "relay-receive-actions");
    if (pending) {
      const copy = el("button", "dialog-primary", state.busy ? "处理中…" : "复制到本机剪贴板");
      copy.type = "button";
      copy.id = "relay-receive-copy";
      copy.disabled = !!state.busy;
      copy.addEventListener("click", function () { relayReceiveCopy(); });
      const ignore = el("button", "dialog-ghost", "忽略");
      ignore.type = "button";
      ignore.id = "relay-receive-ignore";
      ignore.disabled = !!state.busy;
      ignore.addEventListener("click", function () { relayReceiveIgnore(); });
      actions.append(copy, ignore);
    } else {
      const close = el("button", "dialog-ghost", "关闭");
      close.type = "button";
      close.addEventListener("click", function () { closeDialog(true); });
      actions.append(close);
    }
    wrap.append(actions);
    body.append(wrap);
  }
  async function relayReceiveCopy() {
    if (!relayReceiveState || relayReceiveState.busy) return;
    const state = relayReceiveState;
    state.busy = true;
    state.error = "";
    state.status = "核对最新记录并复制中…";
    renderRelayReceive();
    try {
      const current = await fetchCurrentRelayRecord(state.record.message_id);
      if (!current || current.expired || current.state !== "pending_confirmation" || !current.requires_explicit_action) {
        state.busy = false;
        state.status = "";
        state.error = current && current.expired ? "接力已过期：未写入剪贴板，也未标记为已复制" : "接力当前不可确认复制：未写入剪贴板";
        await loadRelay();
        if (relayReceiveState === state) renderRelayReceive();
        return;
      }
      await writeClipboardText(current.text || state.record.text);
      const response = await fetch("/api/v1/relay/" + encodeURIComponent(state.record.message_id) + "/copy", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: "{}",
      });
      const data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      state.busy = false;
      state.error = "";
      state.record = Object.assign({}, state.record, { state: data && data.state ? data.state : "copied", requires_explicit_action: false });
      state.status = "已确认复制：" + (data && data.state ? data.state : "copied");
      await loadRelay();
      if (relayReceiveState === state) renderRelayReceive();
    } catch (error) {
      state.busy = false;
      state.status = "";
      if (error && error.message === "CLIPBOARD_UNAVAILABLE") state.error = "剪贴板不可用：未写入，也未标记为已复制";
      else if (error && error.message === "CLIPBOARD_WRITE_FAILED") state.error = "剪贴板写入失败：未标记为已复制";
      else state.error = "接力操作失败：" + (error && error.message ? error.message : "未知错误");
      renderRelayReceive();
    }
  }
  async function relayReceiveIgnore() {
    if (!relayReceiveState || relayReceiveState.busy) return;
    const state = relayReceiveState;
    state.busy = true;
    state.error = "";
    state.status = "忽略中…";
    renderRelayReceive();
    try {
      const response = await fetch("/api/v1/relay/" + encodeURIComponent(state.record.message_id) + "/ignore", {
        method: "POST", cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: "{}",
      });
      const data = await response.json().catch(function () { return null; });
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      state.busy = false;
      state.error = "";
      state.record = Object.assign({}, state.record, { state: data && data.state ? data.state : "ignored", requires_explicit_action: false });
      state.status = "已忽略：" + (data && data.state ? data.state : "ignored");
      await loadRelay();
      if (relayReceiveState === state) renderRelayReceive();
    } catch (error) {
      state.busy = false;
      state.status = "";
      state.error = "忽略失败：" + (error && error.message ? error.message : "未知错误");
      renderRelayReceive();
    }
  }
  initDirectoryCategories();
  initDevicesWorkspace();
  deviceTab("devices");
  renderDirectoryOverview();
  drawThread();

  function normalizeInboxCounts(counts) {
    return {
      conversations: Number.isFinite(Number(counts && counts.conversations)) ? Number(counts.conversations) : 0,
      total_messages: Number.isFinite(Number(counts && counts.total_messages)) ? Number(counts.total_messages) : 0,
      unread_messages: Number.isFinite(Number(counts && counts.unread_messages)) ? Number(counts.unread_messages) : 0,
    };
  }
  function validInboxCursor(cursor) {
    if (!cursor || typeof cursor !== "object") return false;
    const beforeMs = Number(cursor.before_ms);
    if (!Number.isFinite(beforeMs) || beforeMs < 0 || !Number.isInteger(beforeMs)) return false;
    return typeof cursor.before_id === "string" && /^[0-9a-f]{32}$/i.test(cursor.before_id);
  }
  function threadFromIncoming(incoming) {
    const id = incoming && incoming.conversation_id;
    let existing = threadCache.get(id) || (active && active.conversation_id === id ? active : null);
    if (existing) {
      const preserved = { messages: existing.messages, detail: existing.detail, has_more: existing.has_more, next: existing.next };
      Object.keys(incoming).forEach(function (key) { existing[key] = incoming[key]; });
      if (preserved.messages !== undefined) existing.messages = preserved.messages;
      if (preserved.detail !== undefined) existing.detail = preserved.detail;
      if (preserved.has_more !== undefined) existing.has_more = preserved.has_more;
      if (preserved.next !== undefined) existing.next = preserved.next;
      threadCache.set(id, existing);
      return existing;
    }
    const created = Object.assign({}, incoming);
    threadCache.set(id, created);
    return created;
  }
  function applyInboxFirstPage(state, data) {
    const list = [];
    const seen = new Set();
    (Array.isArray(data.conversations) ? data.conversations : []).forEach(function (item) {
      if (!item || !item.conversation_id || seen.has(item.conversation_id)) return;
      seen.add(item.conversation_id);
      list.push(threadFromIncoming(item));
    });
    state.threads = list;
    state.loaded = true;
    state.pages = 1;
    state.totals = normalizeInboxCounts(data.counts);
    const cursor = validInboxCursor(data.next_cursor) ? { before_ms: Number(data.next_cursor.before_ms), before_id: data.next_cursor.before_id } : null;
    state.nextCursor = cursor;
    state.hasMore = data.has_more === true && !!cursor;
    state.loadMoreError = "";
  }
  function appendInboxPage(state, data) {
    const seen = new Set(state.threads.map(function (item) { return item.conversation_id; }));
    (Array.isArray(data.conversations) ? data.conversations : []).forEach(function (item) {
      if (!item || !item.conversation_id || seen.has(item.conversation_id)) return;
      seen.add(item.conversation_id);
      state.threads.push(threadFromIncoming(item));
    });
    state.pages = (state.pages || 1) + 1;
    const cursor = validInboxCursor(data.next_cursor) ? { before_ms: Number(data.next_cursor.before_ms), before_id: data.next_cursor.before_id } : null;
    state.nextCursor = cursor;
    state.hasMore = data.has_more === true && !!cursor;
    if (data.counts) state.totals = normalizeInboxCounts(data.counts);
    state.loaded = true;
  }
  function updateInboxListControls() {
    const state = inboxStates[inboxFilter];
    if (!state) return;
    const totals = state.totals || { conversations: 0, total_messages: 0, unread_messages: 0 };
    const unreadTab = ui("inbox-unread");
    if (unreadTab) unreadTab.textContent = "未读 " + (totals.unread_messages || 0);
    if (inboxLoadMoreButton) {
      const show = !!(state.hasMore && state.nextCursor) || !!state.loadMoreError;
      inboxLoadMoreButton.hidden = !show;
      inboxLoadMoreButton.disabled = !!state.loadingMore || !!state.loadingFirst;
      inboxLoadMoreButton.textContent = state.loadingMore ? "加载更多中…" : (state.loadMoreError ? "重试加载更多" : "加载更多");
    }
    if (inboxLoadMoreStatus) {
      if (state.loadingMore) {
        inboxLoadMoreStatus.className = "";
        inboxLoadMoreStatus.textContent = "加载更多中…";
      } else if (state.loadMoreError) {
        inboxLoadMoreStatus.className = "error";
        inboxLoadMoreStatus.textContent = "加载更多失败：" + state.loadMoreError + "；已保留当前列表，可重试";
      } else {
        inboxLoadMoreStatus.className = "";
        inboxLoadMoreStatus.textContent = "";
      }
    }
    if (inboxSearchScope) {
      const query = quickFilter.value.trim();
      if (!query) {
        inboxSearchScope.hidden = true;
        inboxSearchScope.textContent = "";
      } else {
        const loaded = threads.length;
        const total = Number.isFinite(Number(totals.conversations)) ? Number(totals.conversations) : loaded;
        const hasMore = state.hasMore || loaded < total;
        inboxSearchScope.hidden = false;
        inboxSearchScope.textContent = "搜索范围：" + (hasMore ? "仅覆盖已加载的 " + loaded + " / " + total + " 个会话" : "覆盖全部 " + loaded + " 个会话");
      }
    }
  }
  function refreshInboxView() {
    applyQuickFilter();
    updateInboxListControls();
  }
  function applyInboxDrafts(data) {
    inboxDraftsEl.replaceChildren();
    const serverDrafts = Array.isArray(data.drafts) ? data.drafts : [];
    const serverDraftKeys = new Set(serverDrafts.map(draft => draft.conversation_id));
    serverDrafts.forEach(function (draft) {
      if (!draftDirty.has(draft.conversation_id)) drafts.set(draft.conversation_id, draft.text);
    });
    Array.from(drafts.keys()).forEach(function (key) {
      if (!serverDraftKeys.has(key) && !draftDirty.has(key) && key !== (active && active.conversation_id)) drafts.delete(key);
    });
    if (active && !draftDirty.has(active.conversation_id) && !editor.value) editor.value = drafts.get(active.conversation_id) || "";
    if (!serverDrafts.length) {
      inboxDraftsEl.append(el("div", "empty", "暂无草稿"));
    }
    serverDrafts.forEach(function (draft) {
      var card = el("div", "notice-card");
      card.append(el("strong", "", "草稿 " + draft.draft_id));
      card.append(el("p", "", draft.text));
      card.append(el("div", "meta", "会话 " + draft.conversation_id.slice(0, 10)));
      inboxDraftsEl.append(card);
    });
  }
  function renderInboxUi(state, data, includeDrafts) {
    threads = state.threads;
    inboxUnreadCount = state.totals ? state.totals.unread_messages : 0;
    inboxStatus.className = "";
    inboxStatus.textContent = "会话 " + state.totals.conversations + " · 未读消息 " + state.totals.unread_messages;
    if (includeDrafts) applyInboxDrafts(data);
    const current = threads.find(function (c) { return c.conversation_id === threadKey(); });
    if (current) {
      active = current;
      syncDevices(devices);
    } else if (!active && threads.length && !editor.value && inboxFilter === "all" && includeDrafts) {
      selectThread(threads[0]);
      ui("app").setAttribute("data-chat", "list");
    }
    refreshInboxView();
    renderDirectoryOverview();
    renderNotificationEvents();
  }
  function renderInbox(data) {
    const state = inboxStates[inboxFilter];
    applyInboxFirstPage(state, data);
    if (inboxFilter === state.filter) renderInboxUi(state, data, true);
  }
  async function selectInboxFilter(key) {
    if (!inboxStates[key]) return;
    const same = inboxFilter === key;
    inboxFilter = key;
    ["all", "unread", "devices"].forEach(function (k) {
      const button = ui("inbox-" + k);
      if (!button) return;
      button.className = k === key ? "active" : "";
      if (typeof button.setAttribute === "function") button.setAttribute("aria-pressed", String(k === key));
    });
    const state = inboxStates[key];
    threads = state.threads;
    if (state.totals) {
      inboxUnreadCount = state.totals.unread_messages || 0;
      inboxStatus.className = "";
      inboxStatus.textContent = "会话 " + state.totals.conversations + " · 未读消息 " + state.totals.unread_messages;
    } else {
      inboxUnreadCount = 0;
      inboxStatus.className = "";
      inboxStatus.textContent = "读取中…";
    }
    refreshInboxView();
    if (same || !state.loaded || !state.threads.length) await loadInbox();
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
      relayRecordsCache = Array.isArray(data.records) ? data.records.slice() : [];
      renderDevicesRelayViews();
      renderNotificationEvents();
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
        drawThread({ scrollToBottom: true });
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
    const filter = inboxFilter;
    const state = inboxStates[filter];
    if (!state) return;
    const seq = ++state.request;
    state.loadingFirst = true;
    state.loadingMore = false;
    state.loadMoreError = "";
    if (inboxFilter === filter) updateInboxListControls();
    try {
      var response = await fetch("/api/v1/inbox?filter=" + encodeURIComponent(filter), {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (seq !== state.request) return;
      if (!response.ok && missingStore(data)) {
        state.loaded = true;
        state.threads = [];
        state.totals = normalizeInboxCounts({ conversations: 0, total_messages: 0, unread_messages: 0 });
        state.nextCursor = null;
        state.hasMore = false;
        if (inboxFilter === filter) {
          threads = [];
          inboxUnreadCount = 0;
          applyInboxDrafts({ drafts: [] });
          inboxStatus.className = "";
          inboxStatus.textContent = "尚未找到消息库 · 请确认数据目录";
          refreshInboxView();
        }
        return;
      }
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      applyInboxFirstPage(state, data);
      if (inboxFilter !== filter) return;
      renderInboxUi(state, data, true);
    } catch (error) {
      if (seq !== state.request) return;
      if (inboxFilter !== filter) return;
      inboxStatus.className = "error";
      inboxStatus.textContent = "收件箱读取失败：" + (error && error.message ? error.message : "未知错误");
    } finally {
      if (seq === state.request) {
        state.loadingFirst = false;
        if (inboxFilter === filter) updateInboxListControls();
      }
    }
  }

  async function loadMoreInbox() {
    const filter = inboxFilter;
    const state = inboxStates[filter];
    if (!state || state.loadingMore || state.loadingFirst || !state.hasMore || !state.nextCursor) return;
    const cursor = state.nextCursor;
    if (!validInboxCursor(cursor)) {
      state.hasMore = false;
      state.nextCursor = null;
      updateInboxListControls();
      return;
    }
    const seq = ++state.request;
    state.loadingMore = true;
    state.loadMoreError = "";
    updateInboxListControls();
    try {
      const url = "/api/v1/inbox?filter=" + encodeURIComponent(filter) +
        "&before_ms=" + encodeURIComponent(String(cursor.before_ms)) +
        "&before_id=" + encodeURIComponent(cursor.before_id);
      var response = await fetch(url, { cache: "no-store", headers: { "X-Asend-Token": token } });
      var data = await response.json().catch(function () { return null; });
      if (seq !== state.request) return;
      if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      appendInboxPage(state, data);
      if (inboxFilter !== filter) return;
      threads = state.threads;
      inboxUnreadCount = state.totals ? state.totals.unread_messages : inboxUnreadCount;
      inboxStatus.className = "";
      inboxStatus.textContent = "会话 " + state.totals.conversations + " · 未读消息 " + state.totals.unread_messages;
      refreshInboxView();
    } catch (error) {
      if (seq !== state.request) return;
      if (inboxFilter !== filter) return;
      state.loadMoreError = error && error.message ? error.message : "未知错误";
    } finally {
      if (seq === state.request) {
        state.loadingMore = false;
        if (inboxFilter === filter) updateInboxListControls();
      }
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

  ["all", "unread", "devices"].forEach(function (key) {
    click("inbox-" + key, function () { selectInboxFilter(key); });
  });
  if (inboxLoadMoreButton) inboxLoadMoreButton.addEventListener("click", loadMoreInbox);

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
      filesMessage.className = "";
      filesMessage.textContent = label + "成功：" + data.state + "（epoch " + data.epoch + "）";
      refreshFileTaskDialog();
    } catch (error) {
      filesMessage.className = "error";
      filesMessage.textContent = label + "失败：" + (error && error.message ? error.message : "未知错误");
      refreshFileTaskDialog();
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
      filesMessage.className = "";
      filesMessage.textContent = conversationId ? "已绑定当前会话" : "已解绑会话";
      refreshFileTaskDialog();
    } catch (error) {
      filesMessage.className = "error";
      filesMessage.textContent = "会话绑定失败：" + (error && error.message ? error.message : "未知错误");
      refreshFileTaskDialog();
    }
  }

  async function loadFiles() {
    try {
      var response = await fetch("/api/v1/files", {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      fileTasks = new Map((Array.isArray(data.items) ? data.items : []).map(function (item) { return [item.transfer_id, item]; }));
      fileCapabilities = data.capabilities || {};
      renderFileTasks();
      renderDevicesFiles();
      await loadFileEvents();
      renderNotificationEvents();
      if (active) drawThread({ preserveAnchor: true });
      refreshFileTaskDialog();
    } catch (error) {
      renderFileTasksError(error);
      renderNotificationEvents();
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
    const seq = ++directoryLoadSeq;
    const status = document.getElementById("directory-status");
    const retry = document.getElementById("directory-retry");
    if (status) { status.className = ""; status.textContent = "读取通讯录中…"; }
    if (retry) retry.hidden = true;
    try {
      var response = await fetch("/api/v1/directory", {
        cache: "no-store",
        headers: { "X-Asend-Token": token },
      });
      var data = await response.json().catch(function () { return null; });
      if (seq !== directoryLoadSeq) return;
      if (!response.ok) {
        throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
      }
      syncDevices(data.devices);
      renderDirectoryOverview();
      renderDevicesWorkspace();
      if (status) {
        status.className = "";
        status.textContent = (Array.isArray(data.devices) && data.devices.length)
          ? "已验证绑定 " + data.devices.length + " 台 · 设备名称未验证"
          : "暂无已验证设备绑定";
      }
      if (retry) retry.hidden = true;
    } catch (error) {
      if (seq !== directoryLoadSeq) return;
      if (status) {
        status.className = "error";
        status.textContent = "通讯录读取失败：" + (error && error.message ? error.message : "未知错误");
      }
      if (retry) retry.hidden = false;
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

  // —— V06 文件中心扩展、通知事件、偏好设置与个人页 ——
  var fileTaskDialogId = null;
  var shareFileDraft = { path: "", addr: "", dataAddr: "" };
  function renderFileSummary(items) {
    const summary = document.getElementById("files-summary");
    if (!summary) return;
    if (!items.length) { summary.textContent = "暂无文件任务"; return; }
    const counts = {};
    items.forEach(function (item) { const label = transferStateLabel(item.state); counts[label] = (counts[label] || 0) + 1; });
    const parts = Object.keys(counts).map(function (key) { return key + " " + counts[key]; });
    summary.textContent = "共 " + items.length + " 个任务 · " + parts.join(" · ");
  }
  function renderFileTasksError(error) {
    const message = error && error.message ? error.message : "未知错误";
    const summary = document.getElementById("files-summary");
    if (summary) summary.textContent = "文件任务读取失败";
    filesEl.replaceChildren(el("div", "empty", "文件任务读取失败：" + message + " · 可刷新重试"));
  }
  function renderFileTasks() {
    const items = Array.from(fileTasks.values());
    renderFileSummary(items);
    filesEl.replaceChildren();
    if (!items.length) {
      const empty = el("div", "empty");
      empty.append(el("span", "", "暂无文件任务 · 可从“共享文件”发送本机文件或等待对端任务"));
      const button = el("button", "dialog-primary", "共享文件");
      button.type = "button";
      button.id = "files-empty-share";
      button.addEventListener("click", function () { openShareFileDialog(button); });
      empty.append(button);
      filesEl.append(empty);
      return;
    }
    items.forEach(function (item) {
      const row = el("button", "file-task file-row state-" + String(item.state || ""));
      row.type = "button";
      row.setAttribute("data-transfer-id", item.transfer_id);
      row.setAttribute("data-state", item.state || "");
      row.setAttribute("tabindex", "-1");
      const tile = el("span", "file-doc-tile state-" + String(item.state || ""));
      tile.append(svgIcon("FileText", 20));
      const body = el("span", "a");
      const name = item.name || item.file_name || item.filename || "文件名待获取";
      const directionLabel = item.direction === "outgoing" ? "发出" : item.direction === "incoming" ? "接收" : "方向未知";
      const progress = typeof item.progress_percent === "number" ? item.progress_percent + "%" : "进度待获取";
      let detail = directionLabel + " · " + formatBytes(item.total_bytes) + " · " + transferStateLabel(item.state) + " · " + progress;
      if (item.retry) detail += " · 可继续发送";
      if (item.saved_evidence) detail += " · 保存证据 有";
      body.append(el("strong", "", name), el("small", "", detail));
      row.append(tile, body, svgIcon("ChevronRight", 16));
      row.addEventListener("click", function () { openFileTaskDetail(item.transfer_id, row); });
      filesEl.append(row);
    });
  }
  function openFileTaskDetail(transferId, opener) {
    fileTaskDialogId = transferId;
    openDialog({
      title: "文件任务",
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) { renderFileTaskDialog(body); },
    });
  }
  function renderFileTaskDialog(body) {
    const target = body || dialogBodyEl;
    if (!target) return;
    target.replaceChildren();
    const item = fileTaskDialogId ? fileTasks.get(fileTaskDialogId) : null;
    if (!item) {
      target.append(el("div", "empty", "文件任务不存在或尚未读取"));
      return;
    }
    const wrap = el("div", "file-task-detail");
    const meta = el("div", "file-task-detail-meta");
    const directionLabel = item.direction === "outgoing" ? "发出" : item.direction === "incoming" ? "接收" : "方向未知";
    const progress = typeof item.progress_percent === "number" ? item.progress_percent + "%" : "进度待获取";
    meta.append(el("p", "meta", "状态：" + transferStateLabel(item.state) + "（" + String(item.state || "未知") + "） · 进度 " + progress));
    meta.append(el("p", "meta", "方向：" + directionLabel + " · 文件 " + String(item.file_count === undefined ? "未知" : item.file_count) + " 个 · " + formatBytes(item.total_bytes)));
    meta.append(el("p", "meta", "会话：" + (item.conversation_id ? "已绑定 " + item.conversation_id.slice(0, 10) : "未绑定会话") + " · epoch " + String(item.epoch === undefined ? "未知" : item.epoch)));
    meta.append(el("p", "meta", "检查点 " + (item.checkpoint_present ? "有" : "无") + " · 最终摘要 " + (item.final_digest_present ? "有" : "无") + " · 保存证据 " + (item.saved_evidence ? "有" : "无")));
    if (item.name) meta.append(el("p", "meta", "名称：" + item.name));
    else meta.append(el("p", "meta", "文件名待获取：当前接口未提供文件名与字节进度字段"));
    if (item.retry && item.direction === "outgoing") {
      meta.append(el("p", "meta", "可继续发送：保留原传输 ID，上次代次 " + String(item.retry.last_epoch)));
    }
    wrap.append(meta);
    const diagnostics = el("details", "file-diagnostics");
    diagnostics.append(el("summary", "", "诊断详情"));
    diagnostics.append(el("span", "meta", "transfer_id " + item.transfer_id));
    diagnostics.append(el("span", "meta", "state " + String(item.state || "") + " · epoch " + String(item.epoch === undefined ? "未知" : item.epoch) + " · file_count " + String(item.file_count === undefined ? "未知" : item.file_count) + " · saved_evidence " + (item.saved_evidence ? "有" : "无")));
    wrap.append(diagnostics);
    if (filesMessage && filesMessage.textContent) {
      wrap.append(el("p", filesMessage.className === "error" ? "meta error" : "meta", filesMessage.textContent));
    }
    const actions = el("div", "file-task-actions");
    if (["ARMED", "WRITING", "CHECK", "RECOVER", "READY"].indexOf(String(item.state || "")) >= 0 && fileCapabilities.pause !== false) {
      const pause = el("button", "dialog-ghost", "暂停");
      pause.type = "button";
      pause.id = "file-task-pause";
      pause.addEventListener("click", function () { fileAction("pause", item.transfer_id, "暂停"); });
      actions.append(pause);
    }
    if (String(item.state || "") === "PAUSED" && fileCapabilities.resume !== false) {
      const resume = el("button", "dialog-primary", "继续");
      resume.type = "button";
      resume.id = "file-task-resume";
      resume.addEventListener("click", function () { fileAction("resume", item.transfer_id, "继续"); });
      actions.append(resume);
    }
    if (item.direction === "outgoing" && String(item.state || "").toUpperCase() === "FAILED" && item.retry && item.conversation_id && fileCapabilities.resume_send !== false) {
      const resumeSend = el("button", "dialog-primary", "继续发送");
      resumeSend.type = "button";
      resumeSend.id = "file-task-send-resume";
      resumeSend.addEventListener("click", function () { fileSendResume(item); });
      actions.append(resumeSend);
    }
    if (active && item.conversation_id !== active.conversation_id) {
      const bind = el("button", "dialog-ghost", "绑定当前会话");
      bind.type = "button";
      bind.id = "file-task-bind";
      bind.addEventListener("click", function () { bindFileConversation(item.transfer_id, active.conversation_id); });
      actions.append(bind);
    }
    if (item.conversation_id) {
      const unbind = el("button", "dialog-ghost", "解绑会话");
      unbind.type = "button";
      unbind.id = "file-task-unbind";
      unbind.addEventListener("click", function () { bindFileConversation(item.transfer_id, null); });
      actions.append(unbind);
    }
    const close = el("button", "dialog-ghost", "关闭");
    close.type = "button";
    close.addEventListener("click", function () { closeDialog(true); });
    actions.append(close);
    wrap.append(actions);
    target.append(wrap);
  }
  function refreshFileTaskDialog() {
    if (dialogEl && dialogEl.open && dialogTitleEl && dialogTitleEl.textContent === "文件任务" && fileTaskDialogId) {
      renderFileTaskDialog(dialogBodyEl);
    }
  }
  async function fileSendResume(item) {
    if (!item || !item.retry || !item.conversation_id) return;
    filesMessage.className = "";
    filesMessage.textContent = "继续发送中…";
    refreshFileTaskDialog();
    const button = document.getElementById("file-task-send-resume");
    if (button) button.disabled = true;
    try {
      const response = await fetch("/api/v1/files/send/resume", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json", "X-Asend-Token": token },
        body: JSON.stringify({
          operation_id: newOperationId(),
          local_domain: item.local_domain,
          local_peer: item.local_peer,
          conversation_id: item.conversation_id,
          addr: item.retry.addr,
          data_addr: item.retry.data_addr,
          target_domain: item.origin_domain,
          target_peer: item.origin_peer,
          target_endpoint: item.endpoint_id,
          path: item.retry.path,
          transfer_id: item.transfer_id,
          last_epoch: item.retry.last_epoch,
        }),
      });
      const data = await response.json().catch(function () { return null; });
      if (!response.ok) {
        const code = data && data.error && data.error.code ? data.error.code : "HTTP " + response.status;
        const message = data && data.error && data.error.message ? data.error.message : "";
        throw new Error(code + (message ? "：" + message : ""));
      }
      filesMessage.className = "";
      filesMessage.textContent = "继续发送成功：" + String(data && data.state ? data.state : "SAVED") + "（epoch " + String(data && data.epoch !== undefined ? data.epoch : "未知") + "）";
      await loadFiles();
      refreshFileTaskDialog();
    } catch (error) {
      filesMessage.className = "error";
      filesMessage.textContent = "继续发送失败：" + (error && error.message ? error.message : "未知错误");
      refreshFileTaskDialog();
    }
  }
  async function openShareFileDialog(opener) {
    if (active && !active.detail) {
      try { await loadConversationDetail(active); } catch (_) {}
    }
    const pathInput = document.getElementById("file-send-path");
    const addrInput = document.getElementById("file-send-addr");
    const dataInput = document.getElementById("file-send-data-addr");
    if (!shareFileDraft.path && pathInput && pathInput.value.trim()) shareFileDraft.path = pathInput.value.trim();
    if (!shareFileDraft.addr && addrInput && addrInput.value.trim()) shareFileDraft.addr = addrInput.value.trim();
    if (!shareFileDraft.dataAddr && dataInput && dataInput.value.trim()) shareFileDraft.dataAddr = dataInput.value.trim();
    const target = fileSendTarget();
    const targetLabel = active
      ? (objectPresentation(active).title + (target ? " · 已验证端点 " + target.targetEndpoint.slice(0, 8) : " · 未找到已验证端点或缺少连接参数"))
      : "未选择会话";
    openDialog({
      title: "共享文件",
      returnFocus: opener || document.activeElement,
      initialFocusId: "file-share-path",
      build: function (body) {
        const wrap = el("div", "share-dialog-body");
        wrap.append(el("div", "share-target", "发送到当前会话：" + targetLabel));
        if (!target) wrap.append(el("p", "meta error", "请先在消息页选择有已验证端点的会话并确认对端控制/数据地址，再共享文件。"));
        const makeField = function (labelText, id, value, placeholder) {
          const label = el("label", "", labelText);
          const input = el("input");
          input.type = "text";
          input.id = id;
          input.value = value || "";
          if (placeholder) input.placeholder = placeholder;
          label.append(input);
          return { label: label, input: input };
        };
        const pathField = makeField("本机文件路径", "file-share-path", shareFileDraft.path, "请输入本机文件绝对路径");
        const addrField = makeField("对端控制地址", "file-share-addr", shareFileDraft.addr, "127.0.0.1:49311");
        const dataField = makeField("对端数据地址", "file-share-data-addr", shareFileDraft.dataAddr, "127.0.0.1:49312");
        wrap.append(pathField.label, addrField.label, dataField.label);
        wrap.append(el("p", "meta", "仅向当前会话的已验证端点发送本机文件路径；不读取浏览器文件内容，也不上传文件内容。"));
        const status = el("div", "share-status", "");
        status.id = "file-share-status";
        status.setAttribute("role", "status");
        wrap.append(status);
        const actions = el("div", "share-dialog-actions");
        const cancel = el("button", "share-cancel", "取消");
        cancel.type = "button";
        cancel.id = "file-share-cancel";
        cancel.addEventListener("click", function () { closeDialog(true); });
        const confirm = el("button", "share-confirm", "确认发送");
        confirm.type = "button";
        confirm.id = "file-share-confirm";
        const sync = function () {
          shareFileDraft.path = pathField.input.value.trim();
          shareFileDraft.addr = addrField.input.value.trim();
          shareFileDraft.dataAddr = dataField.input.value.trim();
          if (pathInput) pathInput.value = shareFileDraft.path;
          if (addrInput) addrInput.value = shareFileDraft.addr;
          if (dataInput) dataInput.value = shareFileDraft.dataAddr;
          confirm.disabled = !target || !shareFileDraft.path || !shareFileDraft.addr || !shareFileDraft.dataAddr;
        };
        [pathField.input, addrField.input, dataField.input].forEach(function (input) {
          input.addEventListener("input", sync);
        });
        sync();
        confirm.addEventListener("click", async function () {
          if (!active || !target) {
            status.className = "share-status error";
            status.textContent = "请先在消息页选择有已验证端点的会话";
            return;
          }
          sync();
          if (!shareFileDraft.path || !shareFileDraft.addr || !shareFileDraft.dataAddr) {
            status.className = "share-status error";
            status.textContent = "请填写本机文件路径、对端控制地址与数据地址";
            return;
          }
          confirm.disabled = true;
          status.className = "share-status";
          status.textContent = "发送中…";
          try {
            const response = await fetch("/api/v1/files/send", {
              method: "POST",
              cache: "no-store",
              headers: { "Content-Type": "application/json", "X-Asend-Token": token },
              body: JSON.stringify({
                operation_id: newOperationId(),
                local_domain: target.localDomain,
                local_peer: target.localPeer,
                conversation_id: active.conversation_id,
                addr: shareFileDraft.addr,
                data_addr: shareFileDraft.dataAddr,
                target_domain: target.targetDomain,
                target_peer: target.targetPeer,
                target_endpoint: target.targetEndpoint,
                path: shareFileDraft.path,
              }),
            });
            const data = await response.json().catch(function () { return null; });
            if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
            status.className = "share-status";
            status.textContent = "已保存 " + String(data.transfer_id || "").slice(0, 12) + " · 摘要 " + String(data.final_digest || "").slice(0, 12);
            if (document.getElementById("file-send-status")) {
              document.getElementById("file-send-status").className = "";
              document.getElementById("file-send-status").textContent = status.textContent;
            }
            await loadFiles();
          } catch (error) {
            status.className = "share-status error";
            status.textContent = "共享失败：" + (error && error.message ? error.message : "未知错误") + "；输入已保留，可重试";
          } finally {
            confirm.disabled = false;
          }
        });
        actions.append(cancel, confirm);
        wrap.append(actions);
        body.append(wrap);
      },
    });
  }
  function noticeEventTitle(notice) {
    const line = String(notice && notice.body || "").split(/\n/)[0].trim();
    return line.length > 24 ? line.slice(0, 24) + "…" : (line || notice.notice_id);
  }
  function notificationEventRow(options) {
    const row = el("button", "notification-event-row" + (options.shortcut ? " notification-shortcut" : ""));
    row.type = "button";
    row.setAttribute("data-key", options.key || "");
    if (options.category) row.setAttribute("data-category", options.category);
    if (options.shortcut) row.setAttribute("data-shortcut", options.shortcut);
    const icon = el("span", "notification-event-icon" + (options.category ? " cat-" + options.categoryKey : ""));
    icon.append(svgIcon(options.icon || "Bell", 20));
    const body = el("span", "a");
    body.append(el("strong", "", options.title || ""), el("small", "", options.subtitle || ""));
    row.append(icon, body, svgIcon("ChevronRight", 16));
    if (typeof options.onClick === "function") row.addEventListener("click", options.onClick);
    return row;
  }
  async function openNoticeFromEvent(notice, opener) {
    const conversation = notice.conversation_id ? (threadCache.get(notice.conversation_id) || Array.from(threadCache.values()).find(function (c) { return c && c.conversation_id === notice.conversation_id; })) : null;
    if (conversation) {
      showPage("messages");
      ui("app").setAttribute("data-chat", "open");
      selectThread(conversation);
      await loadConversationDetail(conversation);
      openNoticeDialog(notice.notice_id, opener || document.activeElement);
      return;
    }
    openStandaloneNoticeDialog(notice, opener);
  }
  function openStandaloneNoticeDialog(notice, opener) {
    openDialog({
      title: "群公告",
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) {
        const card = el("div", "notice-detail");
        card.setAttribute("data-notice-id", notice.notice_id);
        const top = el("div", "notice-detail-top");
        top.append(el("strong", "", "群公告"), el("span", "notice-tag", "第 " + notice.version + " 版"), el("span", notice.needs_acknowledgement ? "notice-state" : "notice-state confirmed", notice.needs_acknowledgement ? "待我确认" : "已确认"));
        card.append(top);
        card.append(el("p", "notice-detail-body", String(notice.body || "")));
        if (notice.needs_acknowledgement) {
          const ack = el("button", "notice-ack", "确认已知悉第 " + notice.version + " 版");
          ack.type = "button";
          ack.addEventListener("click", async function () {
            ack.disabled = true;
            await acknowledgeNotice(notice.notice_id, notice.version);
            renderNotificationEvents();
            closeDialog(true);
          });
          card.append(ack);
        }
        body.append(card);
        body.append(el("p", "meta", "仅打开公告不会登记确认；公告更正后需重新确认。"));
      },
    });
  }
  function renderNotificationEvents() {
    const container = document.getElementById("notification-events");
    if (!container) return;
    container.replaceChildren();
    const rows = [];
    const seen = new Set();
    const add = function (options) {
      if (options.key && seen.has(options.key)) return;
      if (options.key) seen.add(options.key);
      rows.push(notificationEventRow(options));
    };
    add({
      key: "shortcut:preferences",
      shortcut: "preferences",
      icon: "Bell",
      title: "通知与声音",
      subtitle: "分类提示音 · 多端协调",
      onClick: function (event) { openPreferencesDialog("notifications", event.currentTarget); },
    });
    noticesCache.forEach(function (notice) {
      if (!notice || !notice.needs_acknowledgement) return;
      const key = "notice:" + notice.notice_id + ":" + notice.version;
      add({
        key: key,
        category: "公告",
        categoryKey: "notice",
        icon: "Megaphone",
        title: noticeEventTitle(notice),
        subtitle: "第 " + notice.version + " 版 · 待我确认" + (notice.conversation_id ? " · 群公告" : " · 全局公告"),
        onClick: function (event) { openNoticeFromEvent(notice, event.currentTarget); },
      });
    });
    Array.from(threadCache.values()).forEach(function (conversation) {
      if (!conversation || !conversation.unread_count) return;
      const cid = conversation.conversation_id;
      add({
        key: "conversation:" + cid,
        category: "消息",
        categoryKey: "message",
        icon: "MessageCircle",
        title: objectPresentation(conversation).title,
        subtitle: "未读 " + conversation.unread_count + " 条 · 回到会话",
        onClick: function () {
          showPage("messages");
          ui("app").setAttribute("data-chat", "open");
          selectThread(conversation);
        },
      });
    });
    fileTasks.forEach(function (item) {
      const stateLabel = transferStateLabel(item.state);
      const directionLabel = item.direction === "outgoing" ? "发出" : item.direction === "incoming" ? "接收" : "方向未知";
      add({
        key: "file:" + item.transfer_id,
        category: "文件",
        categoryKey: "file",
        icon: "FileText",
        title: item.name || item.file_name || item.filename || "文件名待获取",
        subtitle: directionLabel + " · " + stateLabel + " · " + formatBytes(item.total_bytes),
        onClick: function () { openFileTask(item.transfer_id); },
      });
    });
    relayRecordsCache.forEach(function (record) {
      if (!record || !record.requires_explicit_action) return;
      add({
        key: "relay:" + record.message_id,
        category: "接力",
        categoryKey: "relay",
        icon: "Send",
        title: "来自对端 · " + relayKindLabel(record.relay_kind),
        subtitle: relayClassLabel(record.text) + " · " + String(record.text || "").length + " 字符 · " + String(record.text || "").slice(0, 32) + " · 待复制",
        onClick: function (event) {
          showDevices("notifications", "records");
          openRelayReceiveDialog(record, event.currentTarget);
        },
      });
    });
    add({
      key: "shortcut:device-verify",
      shortcut: "device-verify",
      icon: "ShieldCheck",
      title: "设备验证",
      subtitle: "仅限局域网 · 核对码双向核验",
      onClick: function () {
        showDevices("notifications");
        openDevicesAdvanced("connect");
        var code = document.getElementById("connect-code");
        if (code && typeof code.focus === "function") code.focus({ preventScroll: true });
      },
    });
    const dynamicCount = rows.filter(function (row) { return !row.className.includes("notification-shortcut"); }).length;
    if (!dynamicCount) {
      const empty = el("div", "empty", "暂无待处理事项 · 无待确认公告、未读消息、文件任务或接力记录");
      empty.id = "notification-empty";
      container.append(empty);
    }
    rows.forEach(function (row) { container.append(row); });
  }
  function openNoticeEditorDialog(latest, conversation, opener) {
    openDialog({
      title: "发布或更正公告",
      returnFocus: opener || document.activeElement,
      initialFocusId: "group-notice-body",
      build: function (body) {
        body.append(el("p", "meta", "仅从群管理进入；发布新版会清空已有确认，所有成员需重新确认。"));
        const form = el("div", "notice-editor-form");
        const idLabel = el("label", "", "公告 ID");
        const idInput = el("input");
        idInput.type = "text";
        idInput.id = "group-notice-id";
        idInput.maxLength = 64;
        idInput.value = latest ? latest.notice_id : "group-main";
        idLabel.append(idInput);
        const baseLabel = el("label", "", "当前版本");
        const baseInput = el("input");
        baseInput.type = "text";
        baseInput.id = "group-notice-base";
        baseInput.readOnly = true;
        baseInput.value = String(latest ? latest.version : 0);
        baseLabel.append(baseInput);
        const bodyLabel = el("label", "", "新版正文");
        const bodyInput = el("textarea");
        bodyInput.id = "group-notice-body";
        bodyInput.rows = 5;
        bodyInput.maxLength = 4096;
        bodyInput.value = latest ? (latest.body || "") : "";
        bodyLabel.append(bodyInput);
        form.append(idLabel, baseLabel, bodyLabel);
        body.append(form);
        const status = el("p", "meta", "");
        status.id = "group-notice-status";
        status.setAttribute("role", "status");
        body.append(status);
        const actions = el("div", "settings-dialog-actions");
        const cancel = el("button", "dialog-ghost", "取消");
        cancel.type = "button";
        cancel.addEventListener("click", function () { closeDialog(true); });
        const publish = el("button", "dialog-primary", "发布更正");
        publish.type = "button";
        publish.id = "group-notice-publish";
        publish.addEventListener("click", async function () {
          const noticeId = idInput.value.trim();
          const text = bodyInput.value.trim();
          if (!noticeId || !text) {
            status.className = "meta error";
            status.textContent = "请填写公告 ID 与正文";
            return;
          }
          publish.disabled = true;
          status.className = "meta";
          status.textContent = "发布中…";
          try {
            const baseVersion = Number(baseInput.value || 0);
            const response = await fetch("/api/v1/notices", {
              method: "POST",
              cache: "no-store",
              headers: { "Content-Type": "application/json", "X-Asend-Token": token },
              body: JSON.stringify({
                operation_id: newOperationId(),
                notice_id: noticeId,
                base_version: baseVersion,
                body: text,
                conversation_id: conversation.conversation_id,
              }),
            });
            const data = await response.json().catch(function () { return null; });
            if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
            baseInput.value = String(data.version);
            status.className = "meta";
            status.textContent = "已发布 " + noticeId + " 第 " + data.version + " 版";
            await loadNotices();
            await loadConversationDetailForId(conversation.conversation_id);
            renderNotificationEvents();
          } catch (error) {
            status.className = "meta error";
            status.textContent = "发布失败：" + (error && error.message ? error.message : "未知错误");
            if (error && error.message === "VERSION_CONFLICT") {
              await loadNotices();
              await loadConversationDetailForId(conversation.conversation_id);
              renderNotificationEvents();
            }
          } finally {
            publish.disabled = false;
          }
        });
        actions.append(cancel, publish);
        body.append(actions);
      },
    });
  }
  // —— 偏好设置弹层 ——
  var prefsDialogSection = "root";
  function openPreferencesDialog(section, opener) {
    prefsDialogSection = section || "root";
    openDialog({
      title: prefsDialogSection === "root" ? "偏好设置" : (prefsDialogSection === "notifications" ? "通知与声音" : "设备与接力"),
      returnFocus: opener || document.activeElement,
      initialFocusId: "app-dialog-close",
      build: function (body) { renderPreferencesSection(prefsDialogSection, body); },
    });
  }
  function showPreferencesSection(section) {
    prefsDialogSection = section || "root";
    if (dialogTitleEl) dialogTitleEl.textContent = prefsDialogSection === "root" ? "偏好设置" : (prefsDialogSection === "notifications" ? "通知与声音" : "设备与接力");
    if (!dialogBodyEl) return;
    dialogBodyEl.replaceChildren();
    renderPreferencesSection(prefsDialogSection, dialogBodyEl);
    if (prefsDialogSection === "notifications") quickSendFocus("settings-pref-notifications");
  }
  function renderPreferencesSection(section, body) {
    if (!body) return;
    if (section === "root") {
      body.append(
        dialogAction({ id: "pref-entry-notifications", icon: "Bell", title: "通知与声音", subtitle: "试听、免打扰与多端协调", onClick: function () { showPreferencesSection("notifications"); } }),
        dialogAction({ id: "pref-entry-devices", icon: "MonitorSmartphone", title: "设备与接力", subtitle: "快速投送、同步设置与配对", onClick: function () { showPreferencesSection("devices"); } })
      );
      body.append(el("p", "meta", "偏好仅保存到本机数据目录；不会把通知标记为已读，也不会发送消息。"));
      return;
    }
    if (section === "notifications") {
      if (!prefsDoc) {
        body.append(el("p", "meta error", "偏好尚未载入，无法编辑。"));
        const retry = el("button", "dialog-primary", "重试读取偏好");
        retry.type = "button";
        retry.id = "settings-prefs-retry";
        retry.addEventListener("click", async function () { await loadPreferences(); showPreferencesSection("notifications"); });
        body.append(retry);
        return;
      }
      const draft = JSON.parse(JSON.stringify(prefsDoc.preferences));
      const grid = el("div", "settings-prefs-grid");
      const alertFields = [
        ["notifications_enabled", "settings-pref-notifications", "新消息通知"],
        ["sound_enabled", "settings-pref-sound", "声音提醒"],
        ["show_preview", "settings-pref-preview", "显示预览"],
        ["suppress_multi_device", "settings-pref-suppress", "多端重复提醒抑制"],
        ["do_not_disturb", "settings-pref-dnd", "请勿打扰"],
        ["taskbar_flash", "settings-pref-taskbar", "任务栏闪烁"],
        ["badge_enabled", "settings-pref-badge", "应用角标"],
      ];
      alertFields.forEach(function (field) {
        const label = el("label", "");
        const input = el("input");
        input.type = "checkbox";
        input.id = field[1];
        input.checked = !!draft.alerts[field[0]];
        input.addEventListener("change", function () { draft.alerts[field[0]] = !!input.checked; });
        label.append(input, el("span", "", field[2]));
        grid.append(label);
      });
      const rangeLabel = el("label", "range-label");
      rangeLabel.append(el("span", "", "试听音量"));
      const rangeRow = el("div", "row");
      const range = el("input");
      range.type = "range";
      range.id = "settings-pref-volume";
      range.min = "0";
      range.max = "100";
      range.step = "1";
      range.value = String(draft.audio.volume);
      const rangeValue = el("span", "", draft.audio.volume + "%");
      rangeValue.id = "settings-pref-volume-value";
      range.addEventListener("input", function () {
        draft.audio.volume = Number(range.value);
        rangeValue.textContent = range.value + "%";
      });
      rangeRow.append(range, rangeValue);
      rangeLabel.append(rangeRow);
      grid.append(rangeLabel);
      body.append(grid);
      const status = el("div", "settings-dialog-status", "已载入修订 " + prefsDoc.revision);
      status.id = "settings-prefs-status";
      status.setAttribute("role", "status");
      body.append(status);
      const actions = el("div", "settings-dialog-actions");
      const back = el("button", "dialog-ghost", "返回");
      back.type = "button";
      back.id = "settings-back";
      back.addEventListener("click", function () { showPreferencesSection("root"); });
      const cancel = el("button", "dialog-ghost", "取消");
      cancel.type = "button";
      cancel.id = "settings-prefs-cancel";
      cancel.addEventListener("click", function () { showPreferencesSection("root"); });
      const save = el("button", "dialog-primary", "保存偏好");
      save.type = "button";
      save.id = "settings-prefs-save";
      save.addEventListener("click", async function () {
        save.disabled = true;
        status.className = "settings-dialog-status";
        status.textContent = "保存中…";
        try {
          const response = await fetch("/api/v1/preferences", {
            method: "PUT",
            cache: "no-store",
            headers: { "Content-Type": "application/json", "X-Asend-Token": token },
            body: JSON.stringify({ base_revision: prefsDoc.revision, preferences: draft }),
          });
          const data = await response.json().catch(function () { return null; });
          if (!response.ok) throw new Error(data && data.error ? data.error.code : "HTTP " + response.status);
          applyPreferences(data);
          status.className = "settings-dialog-status";
          status.textContent = "已保存修订 " + data.revision;
        } catch (error) {
          status.className = "settings-dialog-status error";
          status.textContent = "保存失败：" + (error && error.message ? error.message : "未知错误");
        } finally {
          save.disabled = false;
        }
      });
      actions.append(back, cancel, save);
      body.append(actions);
      return;
    }
    if (section === "devices") {
      body.append(
        dialogAction({ id: "pref-entry-open-devices", icon: "MonitorSmartphone", title: "打开我的设备", subtitle: "设备列表、文件传输与同步设置", onClick: function () { closeDialog(false); showDevices("settings", "sync"); } }),
        dialogAction({ id: "pref-entry-manual-pair", icon: "ShieldCheck", title: "手动连接与配对", subtitle: "配对码预览、核对 6 位核对码双向核验", onClick: function () { closeDialog(false); openManualPairing(); } }),
        dialogAction({ id: "pref-entry-quick-send", icon: "Send", title: "快速投送", subtitle: "编辑、选择目标、预览与确认", onClick: function () { closeDialog(false); showDevices("settings", "devices"); openQuickSend(); } })
      );
      body.append(el("p", "meta", "设备名称不可信；投送或配对照常要求当前目录中存在已验证绑定。"));
      const actions = el("div", "settings-dialog-actions");
      const back = el("button", "dialog-ghost", "返回");
      back.type = "button";
      back.id = "settings-back";
      back.addEventListener("click", function () { showPreferencesSection("root"); });
      actions.append(back);
      body.append(actions);
      return;
    }
  }
  function initV06Entries() {
    const share = document.getElementById("share-file-button");
    if (share) share.addEventListener("click", function () { openShareFileDialog(share); });
    const profileDevices = document.getElementById("profile-devices");
    if (profileDevices) profileDevices.addEventListener("click", function () { showDevices("profile", "devices"); });
    const profileNotifications = document.getElementById("profile-notifications");
    if (profileNotifications) profileNotifications.addEventListener("click", function () { showPage("notifications"); });
    const profileSettings = document.getElementById("profile-settings");
    if (profileSettings) profileSettings.addEventListener("click", function () { openPreferencesDialog("root", profileSettings); });
  }
  initV06Entries();
  renderNotificationEvents();

  document.getElementById("publish-notice").addEventListener("click", publishNotice);
  click("notice-use-conversation", useCurrentNoticeConversation);


  quickFilter.addEventListener("input", refreshInboxView);
  document.addEventListener("keydown", function (event) {
    if (dialogEl && dialogEl.open) return;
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
      refreshInboxView();
      quickFilter.blur();
    }
  });

  refresh.addEventListener("click", function () {
    load();
    loadPreferences();
    refreshActiveConversationDetail();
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
