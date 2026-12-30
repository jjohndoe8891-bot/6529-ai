import test from "node:test";
import assert from "node:assert/strict";
import { splitThinking, splitToolCalls } from "../static/markdown.js";
import { apiMessages } from "../static/chat.js";

const call = '<tool_call>{"name":"clock"}</tool_call>';
test("Real thinking and trailing tool calls stay separate", () => {
  const split = splitThinking("plan</think>Answer" + call);
  assert.equal(split.thinking, "plan");
  assert.equal(splitToolCalls(split.answer).text, "Answer");
  assert.equal(splitToolCalls(split.answer).calls[0].name, "clock");
});

test("Quoted markers survive in the answer and history", () => {
  const examples = ["Before\n```xml\n<tool_call>\n```\nAfter", "Use `</think>` here", 'Mention "<tool_call>" here', "Before\n~~~\n</think>\n~~~\nAfter"];
  const reply = { id: "next", role: /** @type {const} */ ("assistant"), content: "" };
  const messages = examples.map((content, i) => ({ ...reply, id: String(i), content }));
  const chat = { id: "chat", title: "", model: "", system: "", updated: 1, messages };
  const history = apiMessages(chat, reply).map(m => m.content);
  const answers = examples.map(s => splitToolCalls(splitThinking(s).answer).text);
  assert.deepEqual([answers, history], [examples, examples]);
  assert.equal(splitToolCalls(examples[0] + call).raw, call);
});
