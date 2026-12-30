// @ts-nocheck
import test from "node:test";
import assert from "node:assert/strict";
import { replies, calls } from "./settings-dom.js";
import { refreshTools, toolsBox } from "../static/tools-settings.js";

const box = toolsBox();
const settings = "POST /ai/v1/tools/settings";
const key = "/ai/v1/tools/search/key";
const reply = {
  tools: [{ key: "runCode", on: true }, { key: "search", on: true }, { key: "readPage", on: false }],
  runHosts: ["saved.test"], search: { keyed: false },
};
const form = id => box.all().find(c => c.tag === "form" && c.field(id));
const toggle = () => box.all().find(c => c["aria-label"] === "Read web pages" && c.role === "switch");
async function start(data = reply) {
  replies["GET /ai/v1/tools"] = [200, data];
  await refreshTools();
  box.field("run-hosts").value = "new.test";
  if (!data.search.keyed) {
    box.field("search-provider").value = "tavily";
    box.field("search-key").value = "draft";
  }
}

test("Saving hosts shows the normalized reply", async () => {
  await start();
  replies[settings] = [200, { ...reply, runHosts: ["normalized.test"] }];
  await form("run-hosts").fire("submit");
  assert.equal(box.field("run-hosts").value, "normalized.test");
});

for (const [action, route, press] of [
  ["host save", settings, () => form("run-hosts").fire("submit")],
  ["key save", `POST ${key}`, () => form("search-key").fire("submit")],
  ["key removal", `DELETE ${key}`, () => box.button("Remove the key").fire()],
  ["switch", settings, () => toggle().fire()],
]) {
  test(`A refused ${action} explains the error on the current card`, async () => {
    await start(route.startsWith("DELETE") ? { ...reply, search: { keyed: true, provider: "brave" } } : reply);
    replies[route] = [400, { error: { message: "change refused" } }];
    await press();
    assert.equal(calls.at(-1), route);
    assert.equal(toggle()["aria-checked"], "false");
    assert.match(box.textContent, /change refused/);
    assert.equal(box.field("run-hosts").value, "new.test");
    if (!route.startsWith("DELETE")) assert.equal(box.field("search-key").value, "draft");
  });
}

test("A clean host field follows a refresh", async () => {
  await start();
  box.field("run-hosts").value = "saved.test";
  replies["GET /ai/v1/tools"] = [200, { ...reply, runHosts: ["updated.test"] }];
  await refreshTools();
  assert.equal(box.field("run-hosts").value, "updated.test");
});

test("Another tool switch preserves hosts, provider and key drafts", async () => {
  await start();
  replies[settings] = [200, { ...reply, tools: [...reply.tools.slice(0, 2), { key: "readPage", on: true }] }];
  await toggle().fire();
  assert.equal(toggle()["aria-checked"], "true");
  assert.deepEqual(["run-hosts", "search-provider", "search-key"].map(id => box.field(id).value),
    ["new.test", "tavily", "draft"]);
});
