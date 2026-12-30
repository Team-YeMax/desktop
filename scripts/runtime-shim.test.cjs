const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync(require.resolve('../js/runtime_shim.js'), 'utf8');

function setup(overrides = {}) {
  const timers = new Map();
  const messages = [];
  const events = new EventTarget();
  const page = {
    addEventListener: events.addEventListener.bind(events),
    removeEventListener: events.removeEventListener.bind(events),
    dispatchEvent: events.dispatchEvent.bind(events),
    HTMLElement: class {},
    __YEMAX_BUNDLE__: {},
    __YEMAX_CONTENT_SCRIPTS__: [],
    console,
    URL,
    navigator: { platform: 'Win32' },
    location: new URL('https://web.max.ru/'),
    document: {
      readyState: 'complete',
      documentElement: { appendChild() {} },
      createElement: () => ({}),
      getElementById: () => null,
    },
    ipc: { postMessage: (value) => messages.push(JSON.parse(value)) },
    setTimeout(fn, delay) {
      timers.set(fn, delay);
      return fn;
    },
    clearTimeout: (fn) => timers.delete(fn),
    setInterval: assert.fail,
    clearInterval: assert.fail,
    __yemaxBackground(chrome, fetch) {
      page.request = () => fetch('https://api.github.com/repos/Team-YeMax/web/releases/latest');
    },
  };
  Object.assign(page, overrides);
  page.window = page.top = page;
  vm.runInNewContext(source, page);
  function fire() {
    const [fn] = timers.keys();
    timers.delete(fn);
    fn();
  }
  return { page, timers, messages, fire, ...page.chrome };
}

test('alarms release one-shot timers and cancel periodic timers', async () => {
  const { alarms, timers, fire } = setup();
  const fired = [];
  alarms.onAlarm.addListener((alarm) => fired.push(alarm.name));
  await alarms.create('once', { delayInMinutes: 1 });
  fire();
  assert.equal(await alarms.get('once'), undefined);
  await alarms.create('repeat', { periodInMinutes: 2 });
  await alarms.create('repeat', { periodInMinutes: 3 });
  assert.equal(timers.size, 1);
  fire();
  assert.equal(timers.size, 1);
  assert.deepEqual(fired, ['once', 'repeat']);
  assert.equal(await alarms.clearAll(), true);
  assert.equal(timers.size, 0);
  assert.equal(await alarms.clearAll(), false);
});

test('native responses, timeout and send failure release timers', async () => {
  const { page, timers, messages, fire } = setup();
  const request = page.request();
  await Promise.resolve();
  page.__YEMAX_NATIVE_DELIVER__({ id: messages[0].id, body: 'ok' });
  assert.equal(await (await request).text(), 'ok');
  assert.equal(timers.size, 0);
  const stalled = page.request();
  await Promise.resolve();
  fire();
  await assert.rejects(stalled, /timed out/);
  page.__YEMAX_NATIVE_DELIVER__({ id: messages[1].id });
  delete page.ipc;
  await assert.rejects(page.request(), /unavailable/);
  assert.equal(timers.size, 0);
});

test('runtime replies resolve directly without polling', async () => {
  const { runtime, timers, fire } = setup();
  assert.equal(await runtime.sendMessage({}), undefined);
  let reply;
  runtime.onMessage.addListener((message, sender, respond) => {
    reply = respond;
    return true;
  });
  const result = runtime.sendMessage({});
  reply('ok');
  assert.equal(await result, 'ok');
  assert.equal(timers.size, 0);
  const stalled = runtime.sendMessage({});
  fire();
  assert.equal(await stalled, undefined);
  reply('late');
  assert.equal(timers.size, 0);
});

test('only Shift + right click in an editor bypasses the MAX menu', () => {
  const { page } = setup();
  let handled = false;
  page.addEventListener('contextmenu', () => { handled = true; });
  for (const shiftKey of [true, false]) {
    for (const field of ['editable', 'input', 'other']) {
      const target = new page.HTMLElement();
      target.closest = () => null;
      target.isContentEditable = field === 'editable';
      target.matches = () => field === 'input';
      const event = new Event('contextmenu', { cancelable: true });
      event.shiftKey = shiftKey;
      event.composedPath = () => [target];
      handled = false;
      page.dispatchEvent(event);
      const native = shiftKey && field !== 'other';
      assert.equal(handled, !native);
      assert.equal(event.defaultPrevented, !native);
    }
  }
});

test('parallel requests share one load listener and release timers', async () => {
  const { page, timers, messages } = setup();
  page.document.readyState = 'loading';
  const requests = [page.request(), page.request()];
  assert.equal(timers.size, 1);
  page.dispatchEvent(new Event('load'));
  await Promise.resolve();
  assert.equal(messages.length, 2);
  for (const { id } of messages) page.__YEMAX_NATIVE_DELIVER__({ id, body: 'ok' });
  await Promise.all(requests);
  assert.equal(timers.size, 0);
});

test('callback replies time out once and only expose lastError during the callback', async () => {
  const { runtime, timers, fire } = setup();
  let reply;
  runtime.onMessage.addListener((message, sender, respond) => {
    reply = respond;
    return true;
  });
  const calls = [];
  const completed = new Promise((resolve) => {
    runtime.sendMessage({}, (value) => {
      calls.push([value, runtime.lastError?.message]);
      resolve();
    });
  });
  assert.equal(timers.size, 1);
  fire();
  await completed;
  reply('late');
  await Promise.resolve();
  assert.deepEqual(calls, [[undefined, 'Message response timed out.']]);
  assert.equal(runtime.lastError, undefined);
  assert.equal(timers.size, 0);
});

test('first response wins and synchronous replies leave no timer', async () => {
  const { runtime, timers } = setup();
  runtime.onMessage.addListener((message, sender, respond) => {
    respond('first');
    respond('second');
    return true;
  });
  assert.equal(await runtime.sendMessage({}), 'first');
  assert.equal(await new Promise(resolve => runtime.sendMessage({}, resolve)), 'first');
  assert.equal(timers.size, 0);
});

function setupRequests() {
  class Request extends EventTarget {
    open(method, url) { this.url = url; }
    send() { this.sent = true; }
    abort() { this.sent = false; }
    setRequestHeader() {}
  }
  const rules = ['||tracker.test^', '||stats.test/events'].map((urlFilter) => ({
    action: { type: 'block' },
    condition: { urlFilter },
  }));
  return setup({
    Event,
    XMLHttpRequest: Request,
    __YEMAX_BUNDLE__: { rulesets: [{ id: 'analytics', rules }] },
  });
}

test('host filters respect domain boundaries, paths and live rule changes', async () => {
  const { page, declarativeNetRequest } = setupRequests();
  const xhr = new page.XMLHttpRequest();
  function blocked(url) {
    xhr.open('GET', url);
    return xhr.readyState === 1;
  }
  assert.equal(blocked('https://cdn.tracker.test/test'), true);
  assert.equal(blocked('https://nottracker.test/test'), false);
  assert.equal(blocked('https://stats.test/EVENTS/start?x=1'), true);
  assert.equal(page.__YEMAX_DESKTOP_DIAG__.blockedSamples.at(-1), 'https://stats.test');
  assert.equal(blocked('https://stats.test/home'), false);
  await declarativeNetRequest.updateEnabledRulesets({ disableRulesetIds: ['analytics'] });
  assert.equal(blocked('https://tracker.test/'), false);
  await declarativeNetRequest.updateEnabledRulesets({ enableRulesetIds: ['analytics'] });
  assert.equal(blocked('https://tracker.test/'), true);
});

test('abort and reuse cancel pending blocked XHR events', () => {
  const { page, timers, fire } = setupRequests();
  const xhr = new page.XMLHttpRequest();
  const events = [];
  xhr.addEventListener('error', () => events.push('error'));
  xhr.addEventListener('loadend', () => events.push('loadend'));
  const start = () => {
    xhr.open('GET', 'https://tracker.test/');
    xhr.send();
    assert.equal(timers.size, 1);
  };
  start();
  xhr.abort();
  assert.equal(timers.size, 0);
  start();
  xhr.open('GET', 'https://allowed.test/');
  xhr.send();
  assert.equal(xhr.sent, true);
  assert.equal(timers.size, 0);
  assert.deepEqual(events, []);
  start();
  fire();
  assert.equal(xhr.readyState, 4);
  assert.deepEqual(events, ['error', 'loadend']);
  assert.equal(timers.size, 0);
});

test('Shift + right button reaches the native editor before MAX handles mouse down', () => {
  const { page } = setup();
  const editor = new page.HTMLElement();
  editor.isContentEditable = true;
  editor.closest = () => editor;
  for (const type of ['focusin', 'pointerdown', 'mousedown']) {
    let handled = false;
    page.addEventListener(type, () => { handled = true; });
    const event = Object.assign(new Event(type, { cancelable: true }), {
      button: 2, shiftKey: true, composedPath: () => [editor],
    });
    page.dispatchEvent(event);
    assert.equal(handled, type === 'focusin');
    assert.equal(event.defaultPrevented, false);
    assert.equal(editor.spellcheck, true);
  }
});

const mediaSource = fs.readFileSync(require.resolve('../js/windows_media.js'), 'utf8');

function mediaPicker(files, accept = 'video/*') {
  class HTMLInputElement extends EventTarget {}
  class DataTransfer {
    files = [];
    items = { add: file => this.files.push(file) };
  }
  const input = Object.assign(new HTMLInputElement(), { files, accept, type: 'file' });
  const window = { addEventListener: input.addEventListener.bind(input) };
  window.top = window;
  vm.runInNewContext(mediaSource, {
    window, location: new URL('https://web.max.ru/'), HTMLInputElement, DataTransfer, Event, File, setTimeout, clearTimeout,
  });
  return input;
}

function atom(type, ...parts) {
  const body = Buffer.concat(parts);
  const header = Buffer.alloc(8);
  header.writeUInt32BE(body.length + 8);
  header.write(type, 4);
  return Buffer.concat([header, body]);
}

test('Windows media input moves MP4 metadata and preserves the media chunks', async () => {
  const header = atom('ftyp', Buffer.from('isom'));
  const media = atom('mdat', Buffer.from('frame'));
  const table = Buffer.alloc(12);
  table.writeUInt32BE(1, 4);
  table.writeUInt32BE(header.length + 8, 8);
  const metadata = atom('moov', atom('trak', atom('mdia', atom('minf', atom('stbl', atom('stco', table))))));
  const file = new File([header, media, metadata], 'clip.MP4', { type: 'application/octet-stream' });
  const image = new File(['image'], 'photo.jpg');
  const input = mediaPicker([file, image]);
  const events = [];
  for (const name of ['input', 'change']) input.addEventListener(name, () => events.push(name));
  input.dispatchEvent(new Event('input'));
  input.dispatchEvent(new Event('change'));
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(events, ['input', 'change']);
  assert.equal(input.files[1], image);
  const result = input.files[0];
  assert.equal(result.type, 'video/mp4');
  assert.equal(result.name, file.name);
  assert.equal(result.lastModified, file.lastModified);
  metadata.writeUInt32BE(header.length + metadata.length + 8, metadata.length - 4);
  assert.deepEqual(Buffer.from(await result.arrayBuffer()), Buffer.concat([header, metadata, media]));
});

test('Windows leaves document uploads and unsupported MP4 layouts intact', async () => {
  const file = new File([atom('ftyp'), atom('moof'), atom('mdat')], 'clip.mp4', { type: 'video/mp4' });
  for (const accept of ['', 'video/*']) {
    const input = mediaPicker([file], accept);
    let count = 0;
    input.addEventListener('change', () => count++);
    input.dispatchEvent(new Event('change'));
    if (!accept) assert.equal(count, 1);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(count, 1);
    assert.equal(input.files[0], file);
  }
});

test('a later selection supersedes pending MP4 preparation', async () => {
  const input = mediaPicker([new File([atom('ftyp')], 'old.mp4')]);
  const names = [];
  input.addEventListener('change', () => names.push(input.files[0].name));
  input.dispatchEvent(new Event('input'));
  input.files = [new File(['photo'], 'new.jpg')];
  input.dispatchEvent(new Event('change'));
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(names, ['new.jpg']);
});
