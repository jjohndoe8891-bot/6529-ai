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

for (const full of [false, true]) {
  test(full ? "Storage eviction keeps the outgoing image" : "A fitting image is sent and saved", async () => {
    store.clear();
    store.set("6529ai.chats", JSON.stringify([{ id: "old", title: "old", updated: 1,
      messages: [{ id: "u", role: "user", content: "old", images: ["data:image/png;base64,AAAA"] }] }]));
    const { get, chat } = await openPage(`quota-${full}`);
    window.setTimeout = () => 0;
    localStorage.setItem = (key, value) => {
      if (value.length > 2000) throw new Error("quota");
      store.set(key, value);
    };
    let body = "";
    globalThis.fetch = async (_, options) => {
      body = String(options?.body);
      return new Response('data: {"choices":[{"delta":{"content":"ok"}}]}\n\n');
    };
    const src = "data:image/png;base64," + "A".repeat(full ? 2500 : 4);
    get("#new-chat").dispatchEvent(new Event("click"));
    chat.sendImageToChat(src);
    get("#chat-model").value = "model";
    get("#message-input").value = "describe";
    get("#composer").dispatchEvent(new Event("submit"));
    await new Promise(resolve => setTimeout(resolve, 0));
    assert.deepEqual(saved().map((/** @type {any} */ c) => c.messages[0].images.length), full ? [0, 0] : [1, 1]);
    const part = JSON.parse(body).messages.at(-1).content[1];
    assert.equal(part?.type, "image_url");
    assert.equal(part.image_url.url, src);
  });
}
