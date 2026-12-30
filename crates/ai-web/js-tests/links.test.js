import test from "node:test";
import assert from "node:assert/strict";
import { renderMarkdown } from "../static/markdown.js";

for (const suffix of ["Foo", "Foo_(bar)"]) {
  test(`Explicit and bare links retain ${suffix} but not surrounding punctuation`, () => {
    const url = `https://example.com/${suffix}`;
    const explicit = renderMarkdown(`[entry](${url})`);
    const bare = renderMarkdown(`(${url}).`);
    assert.deepEqual([explicit, bare].map(html => html.match(/href="([^"]+)"/)?.[1]), [url, url]);
    assert.match(explicit, /entry<\/a><\/p>/);
    assert.match(bare, /<\/a>\)\.<\/p>/);
  });
}
