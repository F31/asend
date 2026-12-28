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
      var response = await apiRequest("/api/v1/snapshot?limit=100", {
        cache: "no-store",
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
      var response = await apiRequest("/api/v1/preferences", {
        cache: "no-store",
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
      var response = await apiRequest("/api/v1/preferences", {
        method: "PUT",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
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
      var response = await apiRequest("/api/v1/notices", {
        cache: "no-store",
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
      var response = await apiRequest("/api/v1/notices", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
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
      var response = await apiRequest("/api/v1/notices/" + encodeURIComponent(noticeId) + "/ack", {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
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





