(function () {
  if (window.top !== window) {
    return;
  }
  if (location.protocol !== 'https:' || location.hostname !== 'web.max.ru') {
    return;
  }
  if (window.__YEMAX_EXTENSION_BOOTSTRAPPED__) {
    return;
  }

  window.addEventListener('contextmenu', (event) => {
    const target = event.composedPath()[0];
    if (event.shiftKey && target instanceof HTMLElement &&
        (target.isContentEditable || target.matches('textarea:read-write, input:read-write'))) {
      event.stopImmediatePropagation();
    }
  }, true);

  if (navigator.platform.startsWith('Win')) {
    window.addEventListener('contextmenu', (event) => event.preventDefault());
  }

  try {
    Object.defineProperty(window, '__YEMAX_EXTENSION_BOOTSTRAPPED__', {
      value: true,
      configurable: false,
      enumerable: false,
      writable: false,
    });
  } catch (error) {
    return;
  }

  const BUNDLE = __YEMAX_BUNDLE__;
  const MANIFEST = BUNDLE.manifest || {};
  const STORAGE_PREFIX = '__yemax_desktop_storage__:';
  const UPDATE_STORAGE_KEY = 'yemaxUpdate';
  let activeExtensionVersion = String(MANIFEST.version || '');

  function isNewerExtensionVersion(candidate, current) {
    const parts = (value) => {
      const match = /^v?(\d+(?:\.\d+){0,3})$/i.exec(String(value || '').trim());
      return match && match[1].split('.').map(Number);
    };
    const a = parts(candidate);
    const b = parts(current);
    if (!a || !b) return false;
    for (let i = 0; i < 4; i += 1) {
      const left = a[i] || 0;
      const right = b[i] || 0;
      if (left !== right) return left > right;
    }
    return false;
  }

  function normalizeExtensionUpdateState(state) {
    if (!state || typeof state !== 'object') return state;
    const newer =
      state.ok !== false &&
      !!state.newer &&
      isNewerExtensionVersion(state.latestVersion, activeExtensionVersion);
    const ret = Object.assign({}, state, { currentVersion: activeExtensionVersion, newer: newer });
    if (state.currentVersion !== activeExtensionVersion) ret.checkedAt = 0;
    if (!newer) {
      ret.runtimeUpdate = false;
      ret.assetUrl = '';
    }
    return ret;
  }

  const DIAG = {
    version: BUNDLE.desktopVersion,
    extensionVersion: String(MANIFEST.version || ''),
    blockedRequests: 0,
    blockedSamples: [],
    nativeBridgeReady: false,
  };
  try {
    Object.defineProperty(window, '__YEMAX_DESKTOP_DIAG__', {
      value: DIAG,
      configurable: true,
      enumerable: false,
      writable: false,
    });
  } catch (error) {}

  const nativeCallbacks = new Map();
  const requestPrefix = Date.now().toString(36) + '-';
  let nativeSeq = 0;
  let nativeWebviewHost = null;
  try {
    nativeWebviewHost = (window.chrome && window.chrome.webview) || null;
  } catch (error) {
    nativeWebviewHost = null;
  }

  function postNative(payload) {
    if (nativeWebviewHost && typeof nativeWebviewHost.postMessage === 'function') {
      nativeWebviewHost.postMessage(payload);
      return true;
    }
    try {
      if (window.chrome && window.chrome.webview && typeof window.chrome.webview.postMessage === 'function') {
        window.chrome.webview.postMessage(payload);
        return true;
      }
    } catch (error) {}
    if (window.ipc && typeof window.ipc.postMessage === 'function') {
      window.ipc.postMessage(payload);
      return true;
    }
    return false;
  }

  window.__YEMAX_NATIVE_DELIVER__ = function (payload) {
    if (!payload || !payload.id) {
      return;
    }
    const entry = nativeCallbacks.get(payload.id);
    if (!entry) {
      return;
    }
    clearTimeout(entry.timeout);
    nativeCallbacks.delete(payload.id);
    if (payload.error) {
      entry.reject(new Error(String(payload.error)));
    } else {
      entry.resolve(payload);
    }
  };

  function nativeRequest(kind, data) {
    return new Promise(function (resolve, reject) {
      const id = requestPrefix + ++nativeSeq;
      const timeout = setTimeout(
        function () {
          nativeCallbacks.delete(id);
          reject(new Error('YeMax native request timed out'));
        },
        kind === 'install_extension_update' ? 120000 : 30000
      );
      nativeCallbacks.set(id, { resolve, reject, timeout });
      try {
        const payload = JSON.stringify(Object.assign({ kind: kind, id: id }, data));
        if (!postNative(payload)) {
          throw new Error('native bridge unavailable');
        }
        DIAG.nativeBridgeReady = true;
      } catch (error) {
        clearTimeout(timeout);
        nativeCallbacks.delete(id);
        reject(error);
      }
    });
  }

  let extensionPageLoaded = document.readyState === 'complete';
  if (!extensionPageLoaded) {
    window.addEventListener(
      'load',
      function () {
        extensionPageLoaded = true;
      },
      { once: true }
    );
  }
  function whenPageReadyForBackground() {
    if (extensionPageLoaded || document.readyState === 'complete') {
      return Promise.resolve();
    }
    return new Promise(function (resolve) {
      function finish() {
        clearTimeout(timer);
        window.removeEventListener('load', finish);
        resolve();
      }
      const timer = setTimeout(finish, 2500);
      window.addEventListener('load', finish, { once: true });
    });
  }

  function bridgeFetch(input, init) {
    const url = typeof input === 'string' ? input : (input && input.url) || '';
    const options = init || {};
    const method = String(options.method || 'GET').toUpperCase();
    if (method !== 'GET') {
      return Promise.reject(new Error('YeMax desktop bridge allows GET only'));
    }
    if (!/^https:\/\/(hub\.mos\.ru|api\.github\.com)\//.test(url)) {
      return Promise.reject(new Error('YeMax desktop bridge blocked a non-allowlisted URL'));
    }
    const headers = {};
    if (options.headers) {
      if (typeof options.headers.forEach === 'function') {
        options.headers.forEach(function (value, key) {
          headers[String(key)] = String(value);
        });
      } else {
        Object.keys(options.headers).forEach(function (key) {
          headers[key] = String(options.headers[key]);
        });
      }
    }
    return whenPageReadyForBackground()
      .then(function () {
        return nativeRequest('http', { url: url, headers: headers });
      })
      .then(function (response) {
        const body = String(response.body || '');
        return {
          ok: !!response.ok,
          status: Number(response.status) || 0,
          statusText: String(response.statusText || ''),
          url: String(response.url || url),
          text: function () {
            return Promise.resolve(body);
          },
          json: function () {
            return Promise.resolve().then(function () {
              return JSON.parse(body);
            });
          },
        };
      });
  }

  function createEvent() {
    const listeners = [];
    return {
      addListener: function (listener) {
        if (typeof listener === 'function' && listeners.indexOf(listener) === -1) {
          listeners.push(listener);
        }
      },
      removeListener: function (listener) {
        const index = listeners.indexOf(listener);
        if (index >= 0) {
          listeners.splice(index, 1);
        }
      },
      hasListener: function (listener) {
        return listeners.indexOf(listener) >= 0;
      },
      _emit: function () {
        const args = arguments;
        return listeners.slice().map(function (listener) {
          try {
            return listener.apply(null, args);
          } catch (error) {
            console.error('[YeMax] listener error', error);
            return undefined;
          }
        });
      },
    };
  }

  function deliver(value, callback) {
    if (typeof callback === 'function') {
      Promise.resolve(value).then(function (result) {
        try {
          callback(result);
        } catch (error) {
          console.error('[YeMax] callback error', error);
        }
      });
      return undefined;
    }
    return Promise.resolve(value);
  }

  const storageOnChanged = createEvent();

  function createStorageArea(name) {
    const key = STORAGE_PREFIX + 'storage:' + name;
    let data = {};
    try {
      const raw = localStorage.getItem(key);
      if (raw) {
        const parsed = JSON.parse(raw);
        if (parsed && typeof parsed === 'object') {
          data = parsed;
        }
      }
    } catch (error) {}

    function persist() {
      try {
        localStorage.setItem(key, JSON.stringify(data));
      } catch (error) {
        console.error('[YeMax] storage persist failed', error);
      }
    }

    if (name === 'local' && data[UPDATE_STORAGE_KEY]) {
      const prior = data[UPDATE_STORAGE_KEY];
      const normalized = normalizeExtensionUpdateState(prior);
      if (JSON.stringify(prior) !== JSON.stringify(normalized)) {
        data[UPDATE_STORAGE_KEY] = normalized;
        persist();
      }
    }

    function get(keys, callback) {
      if (typeof keys === 'function') {
        callback = keys;
        keys = null;
      }
      let result = {};
      if (keys === null || keys === undefined) {
        result = Object.assign({}, data);
      } else if (typeof keys === 'string') {
        if (Object.prototype.hasOwnProperty.call(data, keys)) {
          result[keys] = data[keys];
        }
      } else if (Array.isArray(keys)) {
        keys.forEach(function (item) {
          if (Object.prototype.hasOwnProperty.call(data, item)) {
            result[item] = data[item];
          }
        });
      } else if (typeof keys === 'object') {
        Object.keys(keys).forEach(function (item) {
          result[item] = Object.prototype.hasOwnProperty.call(data, item) ? data[item] : keys[item];
        });
      }
      return deliver(result, callback);
    }

    function set(items, callback) {
      const changes = {};
      let changed = false;
      Object.keys(items || {}).forEach(function (item) {
        const oldValue = data[item];
        const newValue =
          name === 'local' && item === UPDATE_STORAGE_KEY
            ? normalizeExtensionUpdateState(items[item])
            : items[item];
        const had = Object.prototype.hasOwnProperty.call(data, item);
        if (!had || JSON.stringify(oldValue) !== JSON.stringify(newValue)) {
          changes[item] = { oldValue: oldValue, newValue: newValue };
          changed = true;
        }
        data[item] = newValue;
      });
      if (changed) {
        persist();
        Promise.resolve().then(function () {
          storageOnChanged._emit(changes, name);
        });
      }
      return deliver(undefined, callback);
    }

    function remove(keys, callback) {
      const list = Array.isArray(keys) ? keys : [keys];
      const changes = {};
      let changed = false;
      list.forEach(function (item) {
        if (Object.prototype.hasOwnProperty.call(data, item)) {
          changes[item] = { oldValue: data[item], newValue: undefined };
          delete data[item];
          changed = true;
        }
      });
      if (changed) {
        persist();
        Promise.resolve().then(function () {
          storageOnChanged._emit(changes, name);
        });
      }
      return deliver(undefined, callback);
    }

    function clear(callback) {
      const changes = {};
      Object.keys(data).forEach(function (item) {
        changes[item] = { oldValue: data[item], newValue: undefined };
      });
      data = {};
      persist();
      if (Object.keys(changes).length) {
        Promise.resolve().then(function () {
          storageOnChanged._emit(changes, name);
        });
      }
      return deliver(undefined, callback);
    }

    return {
      get: get,
      set: set,
      remove: remove,
      clear: clear,
      _snapshot: function () {
        return Object.assign({}, data);
      },
    };
  }

  const syncStorage = createStorageArea('sync');
  const localStorageArea = createStorageArea('local');

  const alarmsOnAlarm = createEvent();
  const alarmTimers = new Map();

  function cancelAlarm(name) {
    const alarm = alarmTimers.get(name);
    if (!alarm) return false;
    clearTimeout(alarm.timeout);
    return alarmTimers.delete(name);
  }

  function scheduleAlarm(name, scheduledTime, periodInMinutes) {
    cancelAlarm(name);
    const delay = Math.max(0, scheduledTime - Date.now());
    const timeout = setTimeout(function () {
      alarmTimers.delete(name);
      if (periodInMinutes > 0) {
        const next = Date.now() + Math.max(30000, periodInMinutes * 60000);
        scheduleAlarm(name, next, periodInMinutes);
      }
      alarmsOnAlarm._emit({ name, scheduledTime, periodInMinutes });
    }, delay);
    alarmTimers.set(name, { timeout, scheduledTime, periodInMinutes });
  }

  const alarms = {
    create: function (name, info, callback) {
      if (typeof name === 'object' && name) {
        info = name;
        name = '';
      }
      const options = info || {};
      const delay = options.delayInMinutes ?? options.periodInMinutes ?? 0;
      const scheduledTime = typeof options.when === 'number' ? options.when : Date.now() + delay * 60000;
      scheduleAlarm(
        name,
        scheduledTime,
        typeof options.periodInMinutes === 'number' ? options.periodInMinutes : undefined
      );
      return deliver(undefined, callback);
    },
    get: function (name, callback) {
      const timer = alarmTimers.get(name);
      return deliver(
        timer
          ? {
              name: name,
              scheduledTime: timer.scheduledTime,
              periodInMinutes: timer.periodInMinutes,
            }
          : undefined,
        callback
      );
    },
    clear: function (name, callback) {
      return deliver(cancelAlarm(name), callback);
    },
    clearAll: function (callback) {
      const hadAlarms = alarmTimers.size > 0;
      for (const name of alarmTimers.keys()) cancelAlarm(name);
      return deliver(hadAlarms, callback);
    },
    onAlarm: alarmsOnAlarm,
  };

  function compileRuleset(entry) {
    const compiled = [];
    const rules = Array.isArray(entry.rules) ? entry.rules : [];
    rules.forEach(function (rule) {
      if (!rule || !rule.action || rule.action.type !== 'block') {
        return;
      }
      const filter = String((rule.condition && rule.condition.urlFilter) || '');
      if (filter.indexOf('||') !== 0) {
        return;
      }
      let rest = filter.slice(2);
      let host = rest;
      let path = '';
      const caret = rest.indexOf('^');
      if (caret >= 0) {
        rest = rest.slice(0, caret);
      }
      const slash = rest.indexOf('/');
      if (slash >= 0) {
        host = rest.slice(0, slash);
        path = rest.slice(slash);
      } else {
        host = rest;
      }
      host = host.toLowerCase();
      if (!host) {
        return;
      }
      compiled.push({ host: host, path: path.toLowerCase() });
    });
    return { id: String(entry.id), rules: compiled };
  }

  const compiledRulesets = (Array.isArray(BUNDLE.rulesets) ? BUNDLE.rulesets : []).map(compileRuleset);
  const enabledRulesets = new Set();
  (Array.isArray(BUNDLE.rulesets) ? BUNDLE.rulesets : []).forEach(function (entry) {
    if (entry.enabled !== false) {
      enabledRulesets.add(String(entry.id));
    }
  });

  function hostMatches(hostname, suffix) {
    const host = String(hostname || '').toLowerCase();
    return host === suffix || host.endsWith('.' + suffix);
  }

  const blockedUrlCache = new Map();

  function computeBlockedUrl(value) {
    let parsed;
    try {
      parsed = new URL(String(value), location.href);
    } catch (error) {
      return false;
    }
    if (
      parsed.protocol !== 'http:' &&
      parsed.protocol !== 'https:' &&
      parsed.protocol !== 'ws:' &&
      parsed.protocol !== 'wss:'
    ) {
      return false;
    }
    const host = parsed.hostname.toLowerCase();
    const pathname = parsed.pathname.toLowerCase();
    for (let index = 0; index < compiledRulesets.length; index++) {
      const ruleset = compiledRulesets[index];
      if (!enabledRulesets.has(ruleset.id)) {
        continue;
      }
      for (let ruleIndex = 0; ruleIndex < ruleset.rules.length; ruleIndex++) {
        const rule = ruleset.rules[ruleIndex];
        if (!hostMatches(host, rule.host)) {
          continue;
        }
        if (rule.path && pathname.indexOf(rule.path) !== 0) {
          continue;
        }
        return true;
      }
    }
    return false;
  }

  function isBlockedUrl(value) {
    const key = String(value);
    if (key.length > 4096) return computeBlockedUrl(key);
    const cached = blockedUrlCache.get(key);
    if (cached !== undefined) {
      return cached;
    }
    const result = computeBlockedUrl(key);
    if (blockedUrlCache.size >= 256) {
      blockedUrlCache.clear();
    }
    blockedUrlCache.set(key, result);
    return result;
  }

  function noteBlocked(url) {
    DIAG.blockedRequests += 1;
    if (DIAG.blockedSamples.length < 20) {
      DIAG.blockedSamples.push(String(url).slice(0, 200));
    }
  }

  const nativeFetch = typeof window.fetch === 'function' ? window.fetch.bind(window) : null;
  window.fetch = function yemaxDesktopFetch(input, init) {
    const url = typeof input === 'string' ? input : (input && input.url) || '';
    if (url && isBlockedUrl(url)) {
      noteBlocked(url);
      return Promise.resolve(new Response(null, { status: 204, statusText: 'No Content' }));
    }
    if (!nativeFetch) {
      return Promise.reject(new Error('fetch is unavailable'));
    }
    return nativeFetch(input, init);
  };

  if (typeof XMLHttpRequest !== 'undefined' && XMLHttpRequest.prototype) {
    const nativeOpen = XMLHttpRequest.prototype.open;
    const nativeSend = XMLHttpRequest.prototype.send;
    const nativeSetRequestHeader = XMLHttpRequest.prototype.setRequestHeader;
    XMLHttpRequest.prototype.open = function yemaxDesktopXhrOpen(method, url) {
      try {
        delete this.readyState;
      } catch (error) {}
      this.__yemaxBlocked = !!url && isBlockedUrl(url);
      this.__yemaxUrl = String(url || '');
      if (this.__yemaxBlocked) {
        noteBlocked(this.__yemaxUrl);
        try {
          Object.defineProperty(this, 'readyState', {
            configurable: true,
            get: function () {
              return 1;
            },
          });
        } catch (error) {}
        return undefined;
      }
      return nativeOpen.apply(this, arguments);
    };
    XMLHttpRequest.prototype.setRequestHeader = function yemaxDesktopXhrSetHeader() {
      if (this.__yemaxBlocked) {
        return undefined;
      }
      return nativeSetRequestHeader.apply(this, arguments);
    };
    XMLHttpRequest.prototype.send = function yemaxDesktopXhrSend() {
      if (this.__yemaxBlocked) {
        const xhr = this;
        setTimeout(function () {
          try {
            xhr.dispatchEvent(new Event('error'));
            xhr.dispatchEvent(new Event('loadend'));
          } catch (error) {}
        }, 0);
        return undefined;
      }
      return nativeSend.apply(this, arguments);
    };
  }

  if (navigator && typeof navigator.sendBeacon === 'function') {
    const nativeBeacon = navigator.sendBeacon.bind(navigator);
    try {
      navigator.sendBeacon = function yemaxDesktopBeacon(url, data) {
        if (isBlockedUrl(url)) {
          noteBlocked(url);
          return false;
        }
        return nativeBeacon(url, data);
      };
    } catch (error) {}
  }

  if (typeof window.WebSocket === 'function') {
    const NativeWebSocket = window.WebSocket;
    function YemaxDesktopWebSocket(url, protocols) {
      if (isBlockedUrl(url)) {
        noteBlocked(url);
        throw new DOMException('Blocked by YeMax', 'SecurityError');
      }
      if (protocols === undefined) {
        return new NativeWebSocket(url);
      }
      return new NativeWebSocket(url, protocols);
    }
    YemaxDesktopWebSocket.prototype = NativeWebSocket.prototype;
    try {
      Object.setPrototypeOf(YemaxDesktopWebSocket, NativeWebSocket);
      window.WebSocket = YemaxDesktopWebSocket;
    } catch (error) {}
  }

  let pendingExtensionUpdate = null;

  function isExtensionUpdateAssetUrl(url) {
    if (typeof url !== 'string') {
      return false;
    }
    try {
      const parsed = new URL(url);
      const path = parsed.pathname.toLowerCase();
      return (
        parsed.protocol === 'https:' &&
        parsed.hostname === 'github.com' &&
        !parsed.port &&
        !parsed.username &&
        !parsed.password &&
        path.indexOf('/team-yemax/web/releases/download/') === 0 &&
        path.endsWith('/yemax-browser.zip')
      );
    } catch (error) {
      return false;
    }
  }

  function enhanceUpdateState(state) {
    if (!state || typeof state !== 'object') {
      return state;
    }
    state = normalizeExtensionUpdateState(state);
    pendingExtensionUpdate = null;
    if (state.newer && isExtensionUpdateAssetUrl(state.assetUrl)) {
      pendingExtensionUpdate = {
        assetUrl: state.assetUrl,
        latestVersion: state.latestVersion || '',
      };
      return Object.assign({}, state, { runtimeUpdate: true });
    }
    return state;
  }

  function installExtensionUpdate(url) {
    const assetUrl = url || (pendingExtensionUpdate && pendingExtensionUpdate.assetUrl);
    if (!assetUrl) {
      return Promise.reject(new Error('Не найден zip-ассет обновления расширения'));
    }
    if (!isExtensionUpdateAssetUrl(assetUrl)) {
      return Promise.reject(new Error('Ссылка обновления расширения не разрешена'));
    }
    return nativeRequest('install_extension_update', { url: assetUrl }).then(function (result) {
      if (!result || result.ok !== true) {
        throw new Error((result && result.error) || 'установщик не подтвердил обновление');
      }
      if (isNewerExtensionVersion(result.version, activeExtensionVersion)) {
        activeExtensionVersion = String(result.version);
      }
      pendingExtensionUpdate = null;
      localStorageArea.set({
        [UPDATE_STORAGE_KEY]: {
          ok: true,
          currentVersion: activeExtensionVersion,
          latestVersion: activeExtensionVersion,
          newer: false,
          runtimeUpdate: false,
          checkedAt: 0,
        },
      });
      return result;
    });
  }

  function reportExtensionUpdateError(error) {
    const message = error && error.message ? error.message : String(error);
    console.error('[YeMax] extension update failed', error);
    try {
      window.alert('Не удалось установить обновление расширения YeMax:\n' + message);
    } catch (alertError) {}
  }

  const nativeWindowOpen = typeof window.open === 'function' ? window.open.bind(window) : null;
  window.open = function yemaxDesktopWindowOpen(url, target, features) {
    const href = typeof url === 'string' ? url : (url && url.href) || '';
    if (isExtensionUpdateAssetUrl(href)) {
      installExtensionUpdate(href).catch(reportExtensionUpdateError);
      return null;
    }
    if (nativeWindowOpen) {
      return nativeWindowOpen(url, target, features);
    }
    return null;
  };

  const runtimeOnMessage = createEvent();

  function sendMessage(message, callback) {
    if (message && typeof message === 'object' && message.type === 'yemax:apply-update') {
      const updatePromise = installExtensionUpdate(null).then(
        function (result) {
          return { ok: true, version: result && result.version };
        },
        function (error) {
          reportExtensionUpdateError(error);
          return { ok: false, error: String(error && error.message ? error.message : error) };
        }
      );
      if (typeof callback === 'function') {
        updatePromise.then(function (result) {
          chromeShim.runtime.lastError = undefined;
          try {
            callback(result);
          } catch (error) {
            console.error('[YeMax] sendMessage callback error', error);
          }
        });
        return undefined;
      }
      return updatePromise;
    }

    const isUpdateQuery = !!(
      message &&
      typeof message === 'object' &&
      (message.type === 'yemax:get-update-state' || message.type === 'yemax:check-updates')
    );
    const finalizeResponse = function (value) {
      return isUpdateQuery ? enhanceUpdateState(value) : value;
    };

    const listeners = runtimeOnMessage._emit;
    let responded = false;
    let asyncPending = false;
    let responseValue;
    let resolvePending;
    let responseTimer;

    const sendResponse = function (value) {
      if (responded) {
        return;
      }
      responded = true;
      clearTimeout(responseTimer);
      responseValue = finalizeResponse(value);
      if (resolvePending) resolvePending(responseValue);
      if (typeof callback === 'function') {
        Promise.resolve().then(function () {
          chromeShim.runtime.lastError = undefined;
          try {
            callback(responseValue);
          } catch (error) {
            console.error('[YeMax] sendMessage callback error', error);
          }
        });
      }
    };

    let listenerResults = [];
    try {
      listenerResults = listeners(message, { id: chromeShim.runtime.id, url: location.href }, sendResponse);
    } catch (error) {
      console.error('[YeMax] message dispatch failed', error);
    }
    asyncPending = listenerResults.some(function (result) {
      return result === true;
    });

    if (typeof callback === 'function') {
      if (!asyncPending && !responded) {
        responded = true;
        Promise.resolve().then(function () {
          chromeShim.runtime.lastError = {
            message: 'Could not establish connection. Receiving end does not exist.',
          };
          try {
            callback(undefined);
          } catch (error) {
            console.error('[YeMax] sendMessage callback error', error);
          }
          Promise.resolve().then(function () {
            chromeShim.runtime.lastError = undefined;
          });
        });
      }
      return undefined;
    }

    if (responded || !asyncPending) return Promise.resolve(responseValue);
    return new Promise(function (resolve) {
      resolvePending = resolve;
      responseTimer = setTimeout(function () {
        responded = true;
        resolve(undefined);
      }, 60000);
    });
  }

  const runtimeOnInstalled = createEvent();
  const runtimeOnStartup = createEvent();
  const runtimeOnUpdateAvailable = createEvent();

  const chromeShim = {
    runtime: {
      id: 'yemax-desktop-embedded',
      lastError: undefined,
      getManifest: function () {
        return MANIFEST;
      },
      getURL: function (path) {
        const clean = String(path || '').replace(/^\/+/, '');
        if (BUNDLE.resources && Object.prototype.hasOwnProperty.call(BUNDLE.resources, clean)) {
          return BUNDLE.resources[clean];
        }
        return 'https://web.max.ru/__yemax_extension__/' + clean;
      },
      sendMessage: sendMessage,
      reload: function () {
        setTimeout(function () {
          location.reload();
        }, 0);
      },
      onMessage: runtimeOnMessage,
      onInstalled: runtimeOnInstalled,
      onStartup: runtimeOnStartup,
      onUpdateAvailable: runtimeOnUpdateAvailable,
    },
    storage: {
      sync: {
        get: syncStorage.get,
        set: syncStorage.set,
        remove: syncStorage.remove,
        clear: syncStorage.clear,
      },
      local: {
        get: localStorageArea.get,
        set: localStorageArea.set,
        remove: localStorageArea.remove,
        clear: localStorageArea.clear,
      },
      onChanged: storageOnChanged,
    },
    alarms: alarms,
    declarativeNetRequest: {
      updateEnabledRulesets: function (options, callback) {
        const opts = options || {};
        (opts.disableRulesetIds || []).forEach(function (id) {
          enabledRulesets.delete(String(id));
        });
        (opts.enableRulesetIds || []).forEach(function (id) {
          enabledRulesets.add(String(id));
        });
        blockedUrlCache.clear();
        return deliver(undefined, callback);
      },
      updateDynamicRules: function (options, callback) {
        return deliver(undefined, callback);
      },
      getEnabledRulesets: function (callback) {
        return deliver(Array.from(enabledRulesets), callback);
      },
    },
  };

  try {
    const existingChrome = window.chrome && typeof window.chrome === 'object' ? window.chrome : null;
    if (existingChrome) {
      Object.keys(chromeShim).forEach(function (key) {
        try {
          Object.defineProperty(existingChrome, key, {
            value: chromeShim[key],
            configurable: true,
            enumerable: false,
            writable: true,
          });
        } catch (error) {
          try {
            existingChrome[key] = chromeShim[key];
          } catch (innerError) {}
        }
      });
    } else {
      try {
        Object.defineProperty(window, 'chrome', {
          value: chromeShim,
          configurable: true,
          enumerable: true,
          writable: true,
        });
      } catch (error) {
        try {
          window.chrome = chromeShim;
        } catch (innerError) {}
      }
    }
  } catch (error) {}

  function injectStyles() {
    if (document.getElementById('yemax-extension-styles')) {
      return;
    }
    const root = document.head || document.documentElement;
    const style = document.createElement('style');
    style.id = 'yemax-extension-styles';
    style.textContent = (BUNDLE.styles || []).join('\n');
    root.appendChild(style);
  }
  whenDocumentElementReady(injectStyles);

  try {
    __yemaxBackground(
      chromeShim,
      bridgeFetch,
      window.setTimeout.bind(window),
      window.clearTimeout.bind(window),
      window.setInterval.bind(window),
      window.clearInterval.bind(window),
      window.console,
      window.navigator,
      window.location,
      window.Response
    );
  } catch (error) {
    console.error('[YeMax] background script failed', error);
  }

  function runContentScript(script) {
    try {
      script.run(
        chromeShim,
        window.fetch.bind(window),
        window.setTimeout.bind(window),
        window.clearTimeout.bind(window),
        window.setInterval.bind(window),
        window.clearInterval.bind(window),
        window.console,
        window.Response
      );
    } catch (error) {
      console.error('[YeMax] content script failed: ' + script.name, error);
    }
  }

  function scheduleContentScript(script) {
    if (script.runAt === 'document_start' || document.readyState !== 'loading') {
      runContentScript(script);
      return;
    }
    const eventName = script.runAt === 'document_end' ? 'DOMContentLoaded' : 'load';
    const target = eventName === 'load' ? window : document;
    target.addEventListener(
      eventName,
      function () {
        runContentScript(script);
      },
      { once: true }
    );
  }

  function whenDocumentElementReady(callback) {
    if (document.documentElement) {
      callback();
      return;
    }
    const observer = new MutationObserver(function () {
      if (!document.documentElement) return;
      observer.disconnect();
      callback();
    });
    observer.observe(document, { childList: true });
  }

  const contentScripts = __YEMAX_CONTENT_SCRIPTS__ || [];
  const immediateScripts = contentScripts.filter(function (script) {
    return script.world === 'MAIN';
  });
  const deferredScripts = contentScripts.filter(function (script) {
    return script.world !== 'MAIN';
  });
  immediateScripts.forEach(scheduleContentScript);
  if (deferredScripts.length) {
    whenDocumentElementReady(function () {
      deferredScripts.forEach(scheduleContentScript);
    });
  }

  try {
    window.dispatchEvent(
      new CustomEvent('yemax:desktop-extension-ready', {
        detail: { version: DIAG.extensionVersion },
      })
    );
  } catch (error) {}
})();
