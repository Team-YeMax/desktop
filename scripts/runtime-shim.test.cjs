const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync(require.resolve('../js/runtime_shim.js'), 'utf8')
  .replace('__YEMAX_BUNDLE_DATA__;', 'const __YEMAX_BUNDLE__ = {};')
  .replace('__YEMAX_BACKGROUND_FN__;', '')
  .replace('__YEMAX_CONTENT_FNS__;', 'const __YEMAX_CONTENT_SCRIPTS__ = [];');

function setup() {
  const timers = new Map();
  const messages = [];
  const page = {
    console, URL, navigator: {},
    location: new URL('https://web.max.ru/'),
    document: {
      readyState: 'complete',
      documentElement: { appendChild() {} },
      createElement: () => ({}),
      getElementById: () => null,
    },
    ipc: { postMessage: value => messages.push(JSON.parse(value)) },
    setTimeout(fn, delay) {
      timers.set(fn, delay);
      return fn;
    },
    clearTimeout: fn => timers.delete(fn),
    setInterval: assert.fail,
    clearInterval: assert.fail,
    __yemaxBackground(chrome, fetch) {
      page.request = () => fetch('https://api.github.com/repos/Team-YeMax/web/releases/latest');
    },
  };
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
  alarms.onAlarm.addListener(alarm => fired.push(alarm.name));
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
