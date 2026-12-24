const http = require('http');

const port = process.argv[2];
if (!port) {
  console.error('usage: node live-smoke.cjs <cdp-port>');
  process.exit(2);
}

function getJson(url) {
  return new Promise((resolve, reject) => {
    http
      .get(url, (res) => {
        let data = '';
        res.on('data', (chunk) => {
          data += chunk;
        });
        res.on('end', () => {
          try {
            resolve(JSON.parse(data));
          } catch (error) {
            reject(error);
          }
        });
      })
      .on('error', reject);
  });
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

(async () => {
  const tabs = await getJson(`http://127.0.0.1:${port}/json`);
  const page = tabs.find((tab) => tab.type === 'page' && String(tab.url).startsWith('https://web.max.ru/'));
  if (!page) {
    throw new Error('web.max.ru page not found');
  }
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  let seq = 0;
  const pending = new Map();
  ws.onmessage = (event) => {
    const message = JSON.parse(event.data);
    if (message.id && pending.has(message.id)) {
      pending.get(message.id)(message);
      pending.delete(message.id);
    }
  };
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = () => reject(new Error('CDP websocket failed'));
  });

  function send(method, params = {}) {
    return new Promise((resolve) => {
      const id = ++seq;
      pending.set(id, resolve);
      ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async function evaluate(expression) {
    const result = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (result.result && result.result.exceptionDetails) {
      throw new Error('evaluation failed: ' + (result.result.exceptionDetails.text || 'unknown'));
    }
    return result.result && result.result.result ? result.result.result.value : undefined;
  }

  await send('Runtime.enable');

  let ready = false;
  for (let attempt = 0; attempt < 60; attempt++) {
    ready = await evaluate(
      `!!(window.__YEMAX_EXTENSION_BOOTSTRAPPED__ && window.__YEMENYU_CONTENT_LOADED__ && window.__YEMAX_DESKTOP_DIAG__)`
    );
    if (ready) break;
    await sleep(500);
  }
  if (!ready) {
    throw new Error('YeMax extension was not injected into web.max.ru');
  }

  for (let attempt = 0; attempt < 20; attempt++) {
    const bridge = await evaluate(
      `!!(window.__YEMAX_DESKTOP_DIAG__ && window.__YEMAX_DESKTOP_DIAG__.nativeBridgeReady)`
    );
    if (bridge) break;
    await sleep(500);
  }

  const state = await evaluate(`(async () => {
    const result = {
      href: location.href,
      bootstrapped: !!window.__YEMAX_EXTENSION_BOOTSTRAPPED__,
      pageGuard: !!window.__YEMENYU_PAGE_GUARD__,
      contentLoaded: !!window.__YEMENYU_CONTENT_LOADED__,
      styleEl: !!document.getElementById('yemax-extension-styles'),
      styleLen: document.getElementById('yemax-extension-styles')?.textContent.length || 0,
      userAgent: navigator.userAgent,
      manifestVersion: window.chrome?.runtime?.getManifest?.().version || '',
      supporterUrl: window.chrome?.runtime?.getURL?.('icons/supporter.gif') || '',
      diag: window.__YEMAX_DESKTOP_DIAG__ || null,
      storage: null,
      updateState: null,
      badges: null
    };
    try { result.storage = await chrome.storage.sync.get(null); } catch (error) { result.storageError = String(error); }
    try { result.updateState = await new Promise((resolve) => chrome.runtime.sendMessage({ type: 'yemax:get-update-state' }, resolve)); } catch (error) { result.updateError = String(error); }
    try {
      const response = await new Promise((resolve) => chrome.runtime.sendMessage({ type: 'yemax:get-badges' }, resolve));
      result.badges = response ? { ok: !!response.ok, hasBadgesObject: !!(response.badges && typeof response.badges === 'object') } : null;
    } catch (error) { result.badgesError = String(error); }
    return result;
  })()`);

  const failures = [];
  const assert = (condition, message) => {
    if (!condition) failures.push(message);
  };
  assert(state.bootstrapped, 'bundle bootstrap flag is missing');
  assert(state.pageGuard, 'page-guard.js did not run in page world');
  assert(state.contentLoaded, 'content.js did not initialize');
  assert(state.styleEl && state.styleLen > 1000, 'content.css was not injected');
  assert(
    /^Mozilla\/5\.0 .*Firefox\//.test(state.userAgent),
    'page-guard did not override navigator.userAgent'
  );
  assert(/^\d+\.\d+\.\d+/.test(state.manifestVersion), 'manifest version is unavailable');
  assert(
    state.supporterUrl.startsWith('data:image/gif;base64,'),
    'web-accessible supporter image is not embedded'
  );
  assert(
    state.diag && state.diag.nativeBridgeReady === true,
    'native HTTP bridge was not used by background.js'
  );
  assert(
    state.diag && state.diag.extensionVersion === state.manifestVersion,
    'diagnostic version does not match embedded manifest'
  );
  assert(
    state.storage && typeof state.storage.antiAnalytics === 'boolean',
    'chrome.storage.sync shim returned no defaults'
  );
  assert(
    state.updateState && typeof state.updateState === 'object',
    'background onMessage (get-update-state) did not respond'
  );
  assert(state.badges && state.badges.hasBadgesObject, 'background onMessage (get-badges) did not respond');

  console.log(
    JSON.stringify(
      {
        href: state.href,
        manifestVersion: state.manifestVersion,
        styleLen: state.styleLen,
        userAgent: state.userAgent,
        blockedRequests: state.diag ? state.diag.blockedRequests : null,
        updateState: state.updateState ? { ok: state.updateState.ok, error: state.updateState.error } : null,
        badges: state.badges,
      },
      null,
      2
    )
  );

  ws.close();
  if (failures.length) {
    console.error('FAILURES:\n - ' + failures.join('\n - '));
    process.exit(1);
  }
  console.log('LIVE SMOKE OK');
})().catch((error) => {
  console.error('LIVE SMOKE FAILED:', error && error.message ? error.message : error);
  process.exit(1);
});
