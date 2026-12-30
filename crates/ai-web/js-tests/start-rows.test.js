// @ts-check
// Tests for the rows of Provider › Start (provider-start.js): which buttons
// a served model gets when it can't start, and when Start reads itself
// again. Node only, no packages:
//
//     node --test "crates/ai-web/js-tests/*.test.js"

import test from "node:test";
import assert from "node:assert/strict";

import { state } from "../static/page.js";
import { startSection } from "../static/provider-start.js";

/** The little of an element that the section uses. */
class Stub extends EventTarget {
  /** @param {string} tag */
  constructor(tag) {
    super();
    this.tag = tag;
    /** @type {any[]} */
    this.children = [];
    this.dataset = {};
    this.textContent = "";
    this.isConnected = true;
  }
  /** @param {...any} nodes */
  append(...nodes) { this.children.push(...nodes); }
  /** @param {...any} nodes */
  replaceChildren(...nodes) { this.children = nodes; }
  setAttribute() {}
  removeAttribute() {}
}

/** The lengths of the timers the page set. @type {number[]} */
let timers = [];
Object.assign(globalThis, {
  document: { createElement: (/** @type {string} */ tag) => new Stub(tag), createElementNS: (/** @type {string} */ _ns, /** @type {string} */ tag) => new Stub(tag) },
  window: { setTimeout: (/** @type {() => void} */ _fn, /** @type {number} */ ms) => timers.push(ms) },
});

/** @param {any} node @returns {any[]} */
const all = (node) => [node, ...(node.children || []).flatMap(all)];
/** @param {any} node @returns {string} */
const text = (node) => all(node).map((n) => n.textContent || "").join("");

/**
 * Draws Start for one served model.
 * @param {Record<string, unknown>} over What the registry says of it.
 */
async function start(over) {
  const model = {
    name: "m", kind: "model", inputs: ["text"], outputs: ["text"], engines: ["llama.cpp"], licenseClass: "permissive", conditions: 1,
    totalBytes: 2.5e9, filesCid: "bafy", manifestCid: "bafk", served: true, engineState: null, engineDetail: null, engineSince: null,
    engineFault: null, onDisk: true, fetch: null, territory: null, engine: "llama.cpp", cannotServe: null, notStarted: null, ...over,
  };
  /** @type {[string, unknown][]} */
  const posts = [];
  globalThis.fetch = /** @type {typeof fetch} */ (async (path, opts) => {
    if (opts && opts.method === "POST") posts.push([String(path), JSON.parse(String(opts.body))]);
    return Response.json(String(path).endsWith("/registry") ? { index: "bafy", data: [model] } : { license: "Apache-2.0" });
  });
  timers = [];
  state.network = false;
  let reloads = 0;
  const box = /** @type {any} */ (new Stub("div"));
  const machine = { os: "linux", arch: "x86_64", cpu: { model: "c", physical_cores: 8, logical_cores: 8, missing_features: [] }, memory_bytes: 32e9, gpus: [] };
  const ctx = /** @type {any} */ ({ offers: { machine, modelBudget: { bytes: 16e9, suggest_bytes: 16e9, room_bytes: 24e9, runs_on: "cpu" } }, reload: () => { reloads++; } });
  const answer = await startSection.load(box, ctx);
  const buttons = all(box).filter((n) => n.tag === "button");
  return {
    answer: text(answer), row: text(box), posts, timers, reloads: () => reloads, labels: buttons.map(text),
    /** @param {string} label */
    press: async (label) => {
      const b = buttons.find((n) => text(n) === label);
      assert.ok(b, `a button says ${label}`);
      b.dispatchEvent(new Event("click"));
      for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 0));
    },
  };
}

const FAILED = { engineState: "failed", engineDetail: "its GGUF headers don't match" };

test("a served model whose download failed offers Try again and Stop serving", async () => {
  const s = await start({ engineState: "failed", fetch: { state: "failed", detail: "HTTP 404" } });
  assert.match(s.answer, /Try again, or choose another model\./);
  assert.deepEqual(s.labels, ["Try again", "Stop serving"]);
  assert.deepEqual(s.timers, []);
});

test("a served model whose engine starts, or restarts by itself, has no button, and Start follows it", async () => {
  for (const engineState of ["starting", "restarting"]) {
    const s = await start({ engineState });
    assert.deepEqual(s.labels, [], engineState);
    assert.deepEqual(s.timers, [3000], engineState);
  }
});

test("a served model whose engine failed offers Try again and Stop serving", async () => {
  const s = await start(FAILED);
  assert.match(s.answer, /Its engine stopped\. Its row below says why\. Try again, or choose another model\./);
  assert.match(s.row, /Its GGUF headers don't match\./);
  assert.deepEqual(s.labels, ["Try again", "Stop serving"]);
});

test("Start stops reading itself again once the engine failed", async () => {
  assert.deepEqual((await start(FAILED)).timers, []);
});

test("Try again after an engine failed serves the model anew", async () => {
  const s = await start(FAILED);
  await s.press("Try again");
  assert.deepEqual(s.posts, [["/ai/v1/registry/m/serve", { on: false }], ["/ai/v1/registry/m/serve", { on: true }]]);
  assert.equal(s.reloads(), 1);
});
