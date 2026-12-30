import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const css = readFileSync(new URL("../static/ai.css", import.meta.url), "utf8");
const rule = css.match(/\.md ul,\s*\.md ol\s*\{([^}]+)\}/)?.[1] ?? "";

for (const [direction, side] of [["LTR", "left"], ["RTL", "right"]]) {
  test(`${direction} replies reserve space for bullets and numbers`, () => {
    assert.match(rule, new RegExp(`padding-(?:inline-start|${side}):\\s*24px`));
  });
}
