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

for (const early of [false, true]) {
  test(early ? "Submit while decoding keeps all images" : "Submit after decoding sends all images", async () => {
    const counts = [];
    for (const prior of [false, true]) {
      store.clear();
      const { get, chat } = await openPage(`image-${early}-${prior}`);
      const src = "data:image/png;base64,AAAA";
      if (prior) chat.sendImageToChat(src);
      let finish = () => {};
      const wait = new Promise(resolve => { finish = () => resolve({ width: 1, height: 1, close() {} }); });
      Object.assign(globalThis, {
        createImageBitmap: () => wait,
        FileReader: class { result = src; onload = () => {}; readAsDataURL() { this.onload(); } },
      });
      /** @type {number[]} */
      const requests = [];
      globalThis.fetch = async (_, options) => {
        const parts = JSON.parse(String(options?.body)).messages.at(-1).content;
        requests.push(Array.isArray(parts) ? parts.length - 1 : 0);
        return new Response('data: {"choices":[{"delta":{"content":"ok"}}]}\n\n');
      };
      get("#chat-model").value = "model";
      get("#message-input").value = "describe";
      const picker = get("#attach-input");
      picker.files = [new Blob(["image"], { type: "image/png" })];
      picker.dispatchEvent(new Event("change"));
      const send = () => get("#composer").dispatchEvent(new Event("submit"));
      if (early) send();
      finish();
      await new Promise(resolve => setTimeout(resolve, 0));
      if (!requests.length) send();
      await new Promise(resolve => setTimeout(resolve, 0));
      counts.push([...requests, saved()[0].messages[0].images?.length || 0]);
    }
    assert.deepEqual(counts, [[1, 1], [2, 2]]);
  });
}
