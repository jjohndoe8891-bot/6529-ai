import test from "node:test";
import assert from "node:assert/strict";

// Each module instance gets a fresh page. Only the storage map survives reload.
const store = new Map();
const saved = () => JSON.parse(store.get("6529ai.chats"));
class Stub extends EventTarget {
  /** @type {any[]} */ children = [];
  value = "";
  dataset = {};
  classList = { add() {}, remove() {}, toggle() {}, contains() { return false; } };
  /** @param {any[]} items */ append(...items) { this.children.push(...items); }
  /** @param {any[]} items */ replaceChildren(...items) { this.children = items; }
  prepend() {} setAttribute() {} removeAttribute() {} focus() {} remove() {}
  /** @param {string} selector */ querySelector(selector) { return selector.startsWith(":scope") ? new Stub() : null; }
}
/** @param {string} tag */
async function openPage(tag) {
  const nodes = new Map();
  /** @param {string} id @returns {any} */
  function get(id) {
    if (!nodes.has(id)) nodes.set(id, new Stub());
    return nodes.get(id);
  }
  Object.assign(globalThis, {
    Element: Stub, HTMLElement: Stub, HTMLButtonElement: Stub, HTMLSelectElement: Stub,
    HTMLTextAreaElement: Stub, HTMLInputElement: Stub, HTMLFormElement: Stub, HTMLUListElement: Stub,
    document: { body: new Stub(), documentElement: new Stub(), querySelector: get, querySelectorAll: () => [],
      createElement: () => new Stub(), createElementNS: () => new Stub(), addEventListener() {} },
    window: Object.assign(new EventTarget(), { setTimeout, scrollTo() {}, matchMedia: () => ({ matches: false }) }),
    history: { replaceState() {} }, location: { hash: "" }, CSS: { escape: String },
    getComputedStyle: () => ({}), requestAnimationFrame: () => 0,
    localStorage: { getItem: (/** @type {string} */ k) => store.get(k) ?? null,
      setItem: store.set.bind(store), removeItem: store.delete.bind(store) },
  });
  const chat = await import(`../static/chat.js?${tag}`);
  chat.startChat();
  return { get, chat };
}

for (const interrupted of [false, true]) {
  test(interrupted ? "Reload preserves a stopped partial reply" : "Reload keeps a completed reply complete", async () => {
    store.clear();
    const { get } = await openPage(`send-${interrupted}`);
    globalThis.fetch = async () => new Response(new ReadableStream({ start(c) {
      c.enqueue(new TextEncoder().encode('data: {"choices":[{"delta":{"content":"hello"}}]}\n\n'));
      if (!interrupted) c.close();
    }}), { headers: { "content-type": "text/event-stream" } });
    get("#chat-model").value = "model";
    get("#message-input").value = "hi";
    get("#composer").dispatchEvent(new Event("submit"));
    await new Promise(resolve => setTimeout(resolve, 0));
    window.dispatchEvent(new Event("pagehide"));
    const next = await openPage(`reload-${interrupted}`);
    next.get("#folder-forget").dispatchEvent(new Event("click")); // persist recovered state
    const reply = saved()[0].messages[1];
    assert.deepEqual([reply.content, !!reply.stopped, reply.error], ["hello", interrupted, undefined]);
  });
}
