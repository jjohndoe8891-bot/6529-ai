// @ts-nocheck
import test from "node:test";
import assert from "node:assert/strict";
import { calls, replies } from "./settings-dom.js";
import { refreshMcp, mcpBox } from "../static/mcp-settings.js";
import { state } from "../static/page.js";

globalThis.HTMLElement = Object;
document.getElementById = () => null;
const box = mcpBox();
const server = { id: "files", name: "Files", url: "https://example.test", on: true,
  skipped: [], tools: [{ name: "read", modelName: "read", on: true }] };
replies["GET /ai/v1/mcp"] = [200, { on: false, approvals: [], version: 0 }];
replies["GET /ai/v1/mcp/servers"] = [200, { servers: [server] }];
const route = "POST /ai/v1/mcp/servers/files";
replies[route] = [200, {}];
const details = label => box.all().find(c => c.tag === "details" && c.textContent.startsWith(label));

test("A different session starts with an empty server form", async () => {
  await refreshMcp();
  box.field("mcp-add-name").value = "Notes";
  state.session.id = "another";
  await refreshMcp();
  assert.equal(box.field("mcp-add-name").value, "");
  assert.equal(details("Its tools").open, false);
});

test("Refreshing servers preserves the open add form and its draft", async () => {
  await refreshMcp();
  details("Add a server").open = true;
  const draft = { name: "Notes", url: "https://notes.test", token: "draft", kind: "command",
    command: "notes", args: "list", env: "MODE=test" };
  const field = name => box.field(`mcp-add-${name}`);
  for (const [name, value] of Object.entries(draft)) field(name).value = value;
  await field("kind").fire("change");
  await refreshMcp();
  assert.deepEqual(Object.keys(draft).map(name => field(name).value), Object.values(draft));
  assert.equal(details("Add a server").open, true);
});

test("Switching a server tool keeps its list open", async () => {
  await refreshMcp();
  const tools = details("Its tools");
  tools.open = true;
  server.tools[0].on = false;
  const toggle = node => node.all().find(c => c.role === "switch");
  await toggle(tools).fire();
  assert.ok(calls.includes(route));
  assert.notEqual(details("Its tools"), tools);
  assert.equal(toggle(details("Its tools"))["aria-checked"], "false");
  assert.equal(details("Its tools").open, true);
});
