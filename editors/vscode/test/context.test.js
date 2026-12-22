const test = require("node:test");
const assert = require("node:assert");
const { seoMacroContext } = require("../context");

const inside = (text, marker) => {
  const offset = text.indexOf(marker) + marker.length;
  return seoMacroContext(text, offset);
};

test("suggests at the start of a seo! body", () => {
  const text = "fn page() { seo! {\n  \n} }";
  assert.equal(inside(text, "seo! {\n  "), true);
});

test("suggests after a comma", () => {
  const text = 'fn page() { seo! { title: "x",\n  \n} }';
  assert.equal(inside(text, 'title: "x",\n  '), true);
});

test("suggests with a partial field", () => {
  const text = "fn page() { seo! { ti } }";
  assert.equal(inside(text, "seo! { ti"), true);
});

test("does not suggest inside a field value", () => {
  const text = 'fn page() { seo! { title: "Ab" } }';
  assert.equal(inside(text, 'title: "Ab'), false);
});

test("does not suggest outside seo!", () => {
  const text = "fn page() { view! { <p>hi</p> } }";
  assert.equal(inside(text, "view! { "), false);
});

test("stops at the closing brace", () => {
  const text = "fn page() { seo! { title: \"x\" } \n }";
  assert.equal(inside(text, "seo! { title: \"x\" } \n "), false);
});

test("ignores braces inside strings", () => {
  const text = 'fn page() { seo! { title: "a}b",\n  } }';
  assert.equal(inside(text, 'title: "a}b",\n  '), true);
});
