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
    window: { setTimeout, scrollTo() {}, matchMedia: () => ({ matches: false }), addEventListener() {} },
    history: { replaceState() {} }, location: { hash: "" }, CSS: { escape: String },
    getComputedStyle: () => ({}), requestAnimationFrame: () => 0,
    localStorage: { getItem: (/** @type {string} */ k) => store.get(k) ?? null,
      setItem: store.set.bind(store), removeItem: store.delete.bind(store) },
  });
  const chat = await import(`../static/chat.js?${tag}`);
  chat.startChat();
  return { get, chat };
}

for (const stale of [false, true]) {
  test(stale ? "A stale tab preserves another chat" : "A fresh tab preserves another chat", async () => {
    store.clear();
    store.set("6529ai.chats", JSON.stringify(["one", "two"].map(id => ({
      id, title: id, system: "", model: "", updated: 1, messages: [],
    }))));
    /** @param {string} id */
    function tab(id) {
      store.set("6529ai.current", JSON.stringify(id));
      return openPage(id + stale);
    }
    /** @param {Awaited<ReturnType<typeof openPage>>} page */
    function edit(page) {
      page.get("#system-prompt").value = "changed";
      page.get("#system-prompt").dispatchEvent(new Event("input"));
      page.get("#folder-forget").dispatchEvent(new Event("click")); // flush
    }
    const first = await tab("one");
    const second = stale ? await tab("two") : null;
    edit(first);
    assert.equal(saved()[0].system, "changed");
    edit(second || await tab("two"));
    assert.equal(saved()[1].system, "changed");
    assert.equal(saved()[0].system, "changed");
  });
}
