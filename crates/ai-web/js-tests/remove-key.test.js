import test from "node:test";
import assert from "node:assert/strict";
import { bindKeyDialog, loadModels } from "../static/key.js";
import { state, events } from "../static/page.js";

class Stub extends EventTarget {
  value = "";
  dataset = {};
  setAttribute() {} append() {} replaceChildren() {} close() {}
  classList = { toggle() {} };
}
const nodes = new Map();
/** @param {string} id @returns {Stub} */
function get(id) {
  if (!nodes.has(id)) nodes.set(id, new Stub());
  return nodes.get(id);
}
Object.assign(globalThis, {
  HTMLElement: Stub, HTMLButtonElement: Stub, HTMLInputElement: Stub, HTMLDialogElement: Stub, HTMLFormElement: Stub,
  document: { querySelector: get, createElement: () => new Stub(), createElementNS: () => new Stub() },
  window: { setTimeout: () => 0 }, localStorage: { getItem: () => null, removeItem() {} },
});
bindKeyDialog();
let refreshed = false;
events.addEventListener("models", () => { refreshed = true; });
for (const remove of [false, true]) {
  test(remove ? "Remove key refreshes available models" : "Saving an empty key refreshes available models", async () => {
    const results = [];
    for (const authenticated of [true, false]) {
      state.key = "6529ai_example";
      state.session.authenticated = authenticated;
      globalThis.fetch = async () => state.key ? Response.json({ data: [{ id: "old" }] })
        : authenticated ? Response.json({ data: [{ id: "session" }] }) : new Response("", { status: 401 });
      await loadModels();
      assert.equal(state.models[0].id, "old");
      refreshed = false;
      if (remove) get("#key-remove").dispatchEvent(new Event("click"));
      else get("#key-form").dispatchEvent(new Event("submit"));
      await new Promise(resolve => setTimeout(resolve, 0));
      assert.equal(state.key, "");
      results.push([state.models.map(m => m.id), state.modelsLoaded, refreshed]);
    }
    assert.deepEqual(results, [[["session"], true, true], [[], false, true]]);
  });
}
