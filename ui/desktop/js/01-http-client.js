  // Desktop loopback HTTP transport adapter. All API calls go through this
  // boundary so web/mobile shells can substitute their own authentication and
  // transport without touching page/domain modules.
  function apiRequest(path, options) {
    var opts = options || {};
    var headers = Object.assign({}, opts.headers || {});
    if (!Object.prototype.hasOwnProperty.call(headers, "X-Asend-Token")) {
      headers["X-Asend-Token"] = token;
    }
    return fetch(path, Object.assign({ cache: "no-store" }, opts, { headers: headers }));
  }
