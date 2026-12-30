// @ts-nocheck
import test from "node:test";
import assert from "node:assert/strict";
import { replies, calls } from "./settings-dom.js";
import { refreshUpstreams, upstreamsBox } from "../static/upstreams.js";

globalThis.CSS = { escape: id => id };
const box = upstreamsBox();
const list = "GET /ai/v1/upstreams";
const remove = "DELETE /ai/v1/upstreams/openai";
const refused = [500, { error: { message: "could not update companies" } }];

test("A list read failure is visible", async () => {
  replies[list] = refused;
  await refreshUpstreams();
  assert.match(box.textContent, /could not update companies/);
});

test("A removal failure remains visible after rereading the companies", async () => {
  replies[list] = [200, {
    data: [{ id: "openai", name: "OpenAI", models: [], newModels: [], key: "accepted" }],
    kinds: [{ kind: "anthropic", added: false }],
  }];
  replies[remove] = refused;
  await refreshUpstreams();
  assert.doesNotMatch(box.textContent, /could not update companies/);
  await box.button("Remove").fire();
  await box.button("Remove").fire();
  assert.deepEqual(calls.slice(-2), [remove, list]);
  assert.match(box.textContent, /could not update companies/);
});
