// Set CHROME to a local Chrome headless shell to exercise real DOM updates.
import test from "node:test";
import assert from "node:assert/strict";

/** @param {string} module */
const builtin = (module) => import(`node:${module}`);
const { env, getuid } = await builtin("process");
const { execFileSync } = await builtin("child_process");
const { mkdtempSync, writeFileSync, rmSync } = await builtin("fs");
const { tmpdir } = await builtin("os");
const { pathToFileURL } = await builtin("url");

/** @param {string} name @param {string} scenario @param {unknown} expected */
export function browser(name, scenario, expected) {
  const run = env.CHROME ? test : Reflect.get(test, "skip");
  run(name, () => {
    const dir = mkdtempSync(tmpdir() + "/page-");
    try {
      const file = dir + "/index.html";
      writeFileSync(file, `<!doctype html><meta charset=utf-8>
        <base href="${new URL("../static/", import.meta.url)}">
        <div id="provider-root"></div><div id="keys-root"></div><script type=module>
        import './provider.js';
        import './keys.js';
        const root = document.querySelector('#provider-root'), box = root;
        const q = s => document.querySelector(s);
        const button = text => [...document.querySelectorAll('button')].find(b => b.textContent === text);
        const type = (input, value) => { input.value = value; input.dispatchEvent(new Event('input',{bubbles:true})); };
        const timers = new Map(), wait = window.setTimeout.bind(window);
        const settle = () => new Promise(resolve => wait(resolve, 10));
        window.setTimeout = (fn, ms, ...args) => {
          if (ms === 3000 || ms === 10000) { timers.set(ms, fn); return -ms; }
          return wait(fn, ms, ...args);
        };
        const clear = window.clearTimeout.bind(window);
        window.clearTimeout = id => id < 0 ? timers.delete(-id) : clear(id);
        const tick = async ms => { const fn = timers.get(ms); timers.delete(ms); fn(); await settle(); };
        const calls = [], routes = {}, offers = {offers:[],suggestions:[],machine:{os:'linux',gpus:[],cpu:{},disks:[]}};
        const ctx = {offers,reload(){}};
        routes['/offers'] = offers;
        window.fetch = async (url, opts={}) => {
          const path = url.replace('/ai/v1','');
          const key = (opts.method && opts.method !== 'GET' ? opts.method+' ' : '') + path;
          calls.push([key, opts.body && JSON.parse(opts.body)]);
          if (!(key in routes)) throw Error('Unexpected '+key);
          const data = typeof routes[key] === 'function' ? await routes[key]() : routes[key];
          return {ok: !data?.refused, status: data?.refused ? 400 : 200, json: async () => data};
        };
        async function show(id) {
          const p = await import('./provider.js'), page = await import('./page.js');
          for (const v of page.VIEWS) document.body.insertAdjacentHTML('beforeend','<section id="view-'+v+'"></section>');
          p.openSection(id); p.startProvider(); page.showView('provider'); await settle();
          return p;
        }
        try {
          const result = await (async () => { ${scenario} })();
          document.body.textContent = 'RESULT:' + encodeURIComponent(JSON.stringify(result));
        } catch(e) { document.body.textContent = 'ERROR:' + e.stack + ' ' + root.innerText.slice(0,300); }
        </script>`);
      const html = execFileSync(env.CHROME, ["--headless", "--disable-gpu", "--allow-file-access-from-files",
        ...(getuid?.() === 0 ? ["--no-sandbox"] : []), "--user-data-dir=" + dir + "/profile",
        "--virtual-time-budget=2000", "--dump-dom", pathToFileURL(file).href],
      { encoding: "utf8", timeout: 15000, stdio: ["ignore", "pipe", "pipe"] });
      const result = html.match(/<body>RESULT:([^<]+)/);
      assert.ok(result, html.slice(0, 900));
      assert.deepEqual(JSON.parse(decodeURIComponent(result[1])), expected);
    } finally { rmSync(dir, {recursive:true, force:true}); }
  });
}
