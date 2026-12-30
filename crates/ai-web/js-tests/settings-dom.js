// @ts-nocheck
// A settings card's live tree. Read from the root again after each action.
import { state } from "../static/page.js";

class Element extends EventTarget {
  children = [];
  dataset = {};
  value = "";
  open = false;
  label = "";
  classList = { toggle() {} };
  constructor(tag) { super(); this.tag = tag; }
  append(...items) {
    this.children.push(...items);
    if (this.tag === "select" && items[0] && (items[0].selected || !this.value)) this.value = items[0].value;
  }
  focus() {}
  removeAttribute(name) { delete this[name]; }
  querySelector(selector) {
    const id = selector.match(/^\[data-upstream="(.+)"\] \[aria-live\]$/)?.[1];
    if (!id) throw Error(selector);
    return this.all().find(c => c.dataset.upstream === id)?.all().find(c => c["aria-live"]);
  }
  replaceChildren(...items) { this.children = items; }
  setAttribute(name, value) { this[name] = String(value); }
  getAttribute(name) { return this[name]; }
  get textContent() { return this.label + this.children.map(c => c.textContent ?? c).join(""); }
  set textContent(text) { this.label = text; }
  all() { return [this, ...this.children.flatMap(c => c instanceof Element ? c.all() : [])]; }
  field(id) { return this.all().find(c => c.id === id); }
  button(label) { return this.all().filter(c => c.tag === "button" && c.textContent === label).at(-1); }
  async fire(type = "click") {
    this.dispatchEvent(new Event(type));
    await new Promise(resolve => setImmediate(resolve));
  }
}

globalThis.HTMLInputElement = class { static [Symbol.hasInstance](el) { return el.tag === "input"; } };
globalThis.HTMLSelectElement = class { static [Symbol.hasInstance](el) { return el.tag === "select"; } };
globalThis.HTMLTextAreaElement = class { static [Symbol.hasInstance](el) { return el.tag === "textarea"; } };
globalThis.document = { createElementNS: (_, tag) => new Element(tag), createElement: tag => new Element(tag) };
state.session = { authenticated: true, id: "session", csrf: "test" };
export const replies = {};
export const calls = [];
globalThis.fetch = async (path, options) => {
  const route = `${options.method || "GET"} ${path}`;
  calls.push(route);
  const [status, body] = replies[route];
  return Response.json(body, { status });
};
