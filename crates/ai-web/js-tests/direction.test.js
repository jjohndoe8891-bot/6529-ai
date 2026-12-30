import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const css = readFileSync(new URL("../static/ai.css", import.meta.url), "utf8");
const selectors = [...css.matchAll(/([^{}]+)\{[^{}]*unicode-bidi:\s*plaintext;/g)]
  .flatMap(m => m[1].split(",").map(s => s.trim()));

test("Paragraphs infer direction while code stays isolated", () => {
  assert.ok(selectors.includes(".md p"));
  assert.match(css, /code, pre,[^{]*\{ direction: ltr; unicode-bidi: isolate;/);
});

test("List items and headings infer direction", () => {
  const blocks = ["li", "h1", "h2", "h3", "h4", "h5", "h6"];
  assert.deepEqual(blocks.filter(tag => !selectors.includes(`.md ${tag}`)), []);
});
