// @ts-check
// Tests for the Speech screen (speech.js): which clip is turned into text,
// and that the text shown is that clip's. Node only, no packages:
//
//     node --test "crates/ai-web/js-tests/*.test.js"

import test from "node:test";
import assert from "node:assert/strict";

import { startSpeech } from "../static/speech.js";

/** The little of an element that the screen uses. */
class Stub extends EventTarget {
  value = "";
  src = "";
  hidden = true;
  disabled = false;
  /** @type {any[]} */
  files = [];
  /** @type {any[]} */
  children = [];
  textContent = "";
  classList = { toggle() {}, replace() {} };
  /** @param {...any} nodes */
  append(...nodes) { this.children.push(...nodes); }
  prepend() {}
  /** @param {...any} nodes */
  replaceChildren(...nodes) { this.children = nodes; }
  setAttribute() {}
}

/** @type {Map<string, Stub>} */
const nodes = new Map();
/** @param {string} id */
function get(id) {
  let node = nodes.get(id);
  if (!node) nodes.set(id, node = new Stub());
  return node;
}
Object.assign(globalThis, {
  HTMLElement: Stub, HTMLButtonElement: Stub, HTMLInputElement: Stub, HTMLSelectElement: Stub, HTMLTextAreaElement: Stub, HTMLFormElement: Stub, HTMLAudioElement: Stub,
  document: { querySelector: get, createElement: () => new Stub(), createElementNS: () => new Stub() },
});
startSpeech();

/** @typedef {{ name: string, answer: (text: string) => void, aborted: () => boolean }} Sent */

/** The clips sent, each answered by the test; a stopped one fails as fetch does. */
function server() {
  /** @type {Sent[]} */
  const sent = [];
  get("#speech-model").value = "whisper";
  get("#speech-text").value = "";
  globalThis.fetch = /** @type {typeof fetch} */ ((_path, opts) => new Promise((resolve, reject) => {
    const signal = /** @type {AbortSignal} */ (opts && opts.signal);
    signal.addEventListener("abort", () => reject(signal.reason));
    const file = /** @type {File} */ (/** @type {FormData} */ (opts && opts.body).get("file"));
    sent.push({ name: file.name, answer: (text) => resolve(Response.json({ text })), aborted: () => signal.aborted });
  }));
  return sent;
}
/** Lets what waits run. */
const settle = async () => { for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 0)); };
/** @param {string} name */
async function choose(name) {
  get("#audio-file").files = [new File([name], name)];
  get("#audio-file").dispatchEvent(new Event("change"));
  await settle();
}
const status = () => get("#speech-status").children.map((c) => c.textContent).join("");

test("a clip is sent as it is chosen, and its text shows", async () => {
  const sent = server();
  await choose("one.wav");
  assert.ok(get("#transcribe").disabled);
  assert.ok(!get("#transcribe-cancel").hidden);
  sent[0].answer("words of one");
  await settle();
  assert.deepEqual(sent.map((s) => s.name), ["one.wav"]);
  assert.equal(get("#speech-text").value, "words of one");
  assert.ok(!get("#transcribe").disabled);
  assert.ok(get("#transcribe-cancel").hidden);
});

test("clips chosen one after the other each show their own text", async () => {
  const sent = server();
  await choose("one.wav");
  sent[0].answer("words of one");
  await settle();
  await choose("two.wav");
  sent[1].answer("words of two");
  await settle();
  assert.deepEqual(sent.map((s) => s.name), ["one.wav", "two.wav"]);
  assert.equal(get("#speech-text").value, "words of two");
});

test("a clip chosen while another is turned into text is the one whose text shows", async () => {
  const sent = server();
  await choose("one.wav");
  await choose("two.wav");
  sent[0].answer("words of one");
  await settle();
  if (sent[1]) sent[1].answer("words of two");
  await settle();
  assert.deepEqual(sent.map((s) => s.name), ["one.wav", "two.wav"]);
  assert.equal(get("#speech-text").value, "words of two");
  assert.equal(status(), "");
});

test("the newer clip keeps Cancel and its status while the older one ends", async () => {
  const sent = server();
  await choose("one.wav");
  await choose("two.wav");
  assert.equal(sent.length, 2);
  assert.ok(sent[0].aborted(), "the older clip's request stops");
  assert.equal(status(), "Turning speech into text...");
  assert.ok(get("#transcribe").disabled);
  assert.ok(!get("#transcribe-cancel").hidden);
  get("#transcribe-cancel").dispatchEvent(new Event("click"));
  await settle();
  assert.ok(sent[1].aborted());
  assert.ok(!get("#transcribe").disabled);
  assert.ok(get("#transcribe-cancel").hidden);
});
