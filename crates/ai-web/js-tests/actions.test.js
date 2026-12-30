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
  /** @param {string} selector */ querySelector(selector) {
    return this.children.find(c => selector === `[data-id="${c.dataset?.id}"]` ||
      c.className?.split(" ").some((/** @type {string} */ name) => selector === `:scope > .${name}`)) || null;
  }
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

for (const during of [false, true]) {
  test(during ? "Background completion restores reply actions" : "Selecting after completion shows reply actions", async () => {
    const actions = [];
    for (const cut of [false, true]) {
      store.clear();
      const base = { model: "model", system: "", updated: 1 };
      const last = { id: "last", role: "assistant", content: "partial", stopped: !cut, cut: cut ? 100 : undefined };
      store.set("6529ai.chats", JSON.stringify([{ ...base, id: "live", title: "live", messages: [] },
        { ...base, id: "other", title: "other", messages: [last] }]));
      store.set("6529ai.current", JSON.stringify("live"));
      const { get } = await openPage(`actions-${during}-${cut}`);
      globalThis.fetch = async () => new Response('data: {"choices":[{"delta":{"content":"ok"}}]}\n\n');
      get("#chat-model").value = "model";
      get("#message-input").value = "hi";
      get("#composer").dispatchEvent(new Event("submit"));
      const select = () => get("#chat-list").children[1].children[0].dispatchEvent(new Event("click"));
      const button = () => get("#messages").children[0].querySelector(":scope > .ai-meta").children
        .find((/** @type {any} */ n) => ["Try again", "Go on"].includes(n.textContent))?.textContent;
      if (during) { select(); assert.equal(button(), undefined); }
      await new Promise(resolve => setTimeout(resolve, 0));
      if (!during) select();
      assert.equal(saved()[0].messages.at(-1).content, "ok");
      assert.equal(get("#send").disabled, false);
      actions.push(button());
    }
    assert.deepEqual(actions, ["Try again", "Go on"]);
  });
}
