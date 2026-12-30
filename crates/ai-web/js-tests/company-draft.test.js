// @ts-nocheck
import test from "node:test";
import assert from "node:assert/strict";
import { replies } from "./settings-dom.js";
import { refreshUpstreams, upstreamsBox } from "../static/upstreams.js";
import { state } from "../static/page.js";

const box = upstreamsBox();
replies["GET /ai/v1/upstreams"] = [200, {
  data: [{ id: "openai", name: "OpenAI", models: [], newModels: [], key: "accepted" }],
  kinds: [{ kind: "openai-compatible", added: false }],
}];
replies["GET /ai/v1/upstreams/openai/available"] = [200, { available: [] }];
const fields = () => ["name", "base", "key"].map(name => box.field(`upstream-${name}`));
const draft = ["Other", "https://example.test/v1", "draft"];
function typeDraft() {
  fields().forEach((input, i) => { input.value = draft[i]; });
}

test("A new session has no previous company draft", async () => {
  await refreshUpstreams();
  typeDraft();
  state.session.id = "another";
  await refreshUpstreams();
  assert.deepEqual(fields().map(x => x.value), ["", "", ""]);
});

for (const [open, close] of [["Remove", "Keep OpenAI"], ["Choose models", "Cancel"]]) {
  test(`${open} and ${close} keep the add-company draft`, async () => {
    await refreshUpstreams();
    typeDraft();
    await box.button(open).fire();
    const opened = fields().map(x => x.value);
    typeDraft();
    await box.button(close).fire();
    assert.equal(box.button(close), undefined);
    assert.deepEqual([opened, fields().map(x => x.value)], [draft, draft]);
  });
}
