// @ts-nocheck
import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";

globalThis.localStorage = { getItem: () => "de-DE" };
globalThis.fetch = async path => new Response(readFileSync(new URL(`../static${path}`, import.meta.url)));
const { alwaysWords, SERVER_TOOL_WORDS } = await import("../static/mcp.js");

test("German MCP tool labels come from the shipped catalog", () => {
  assert.equal(SERVER_TOOL_WORDS.write_file, "Datei schreiben");
});

for (const tool of ["write_file", "delete_file", "run_code", "other_tool"]) {
  test(`German ongoing approval names ${tool} without English filler`, () => {
    const label = alwaysWords({ tool });
    assert.doesNotMatch(label, /\b(writes|deletes|runs|calls)\b/);
    assert.ok(label.includes(SERVER_TOOL_WORDS[tool] || tool));
    assert.match(label, /ab jetzt erlauben/);
  });
}
