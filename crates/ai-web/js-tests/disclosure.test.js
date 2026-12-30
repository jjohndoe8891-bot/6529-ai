import test from "node:test";
import assert from "node:assert/strict";
import { accountCards } from "../static/account.js";
import { grantBody } from "../static/grant.js";

class NodeStub extends EventTarget {
  open = false;
  dataset = {};
  /** @type {any[]} */ children = [];
  /** @param {any[]} items */ append(...items) { this.children.push(...items); }
  setAttribute() {} removeAttribute() {}
}
const create = () => new NodeStub();
Object.assign(globalThis, { document: { createElement: create, createElementNS: create },
  window: new EventTarget(), location: {}, fetch: async () => Response.json({ code: "join-result" }) });

/** @param {any} node @returns {any[]} */
function all(node) { return [node, ...(node?.children || []).flatMap(all)]; }

/** @param {boolean} sign */
function panel(sign) {
  /** @type {any} */
  const state = { gf: { phase: "review", draft: { digest: "sample", typed: { message: { keys: [] } } } } };
  /** @type {any} */
  const account = { servingKey: "ab".repeat(32), network: { name: "local" }, linked: false };
  /** @type {any} */
  let details;
  function rerender() {
    const nodes = sign ? grantBody(state, /** @type {any} */ ({ rerender }), /** @type {any} */ ({})).main : accountCards(account, rerender);
    details = nodes.flatMap(all).find(n => n?.className === "ways mt16");
  }
  rerender();
  return () => details;
}

test("Unused account panels start closed", () => {
  for (const sign of [false, true]) assert.equal(panel(sign)().open, false);
});

test("Join result and signature error remain visible", async () => {
  const visible = [];
  for (const sign of [false, true]) {
    const current = panel(sign);
    const before = current();
    before.open = true;
    const input = all(before).find(n => n.id === (sign ? "offsig" : "other-account"));
    input.value = sign ? "bad" : "0x" + "a".repeat(40);
    input.dispatchEvent(new Event("input"));
    const button = all(before).find(n => n.type === "button" && (sign ? all(n).some(x => x.textContent === "Send the signature") : n.textContent?.startsWith("Show this")));
    button.dispatchEvent(new Event("click"));
    await new Promise(resolve => setTimeout(resolve, 0));
    assert.notEqual(current(), before);
    assert.ok(all(current()).some(n => n.textContent === (sign ? "A signature is 0x and 130 characters." : "join-result")));
    visible.push(current().open);
  }
  assert.deepEqual(visible, [true, true]);
});
