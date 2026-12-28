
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

