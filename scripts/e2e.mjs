// End-to-end smoke test for the demo app, driven through Chrome DevTools
// Protocol. No npm dependencies: Node 22+ (global fetch + WebSocket) and a
// running Chrome with --remote-debugging-port are enough.
//
// Usage:
//   ./target/debug/rux serve --port 4173 &
//   google-chrome-stable --headless=new --no-sandbox \
//     --user-data-dir=/tmp/rux-chrome --remote-debugging-port=9222 about:blank &
//   node scripts/e2e.mjs
//
// Environment:
//   RUX_URL  app URL        (default http://127.0.0.1:4173)
//   CDP_URL  devtools URL   (default http://127.0.0.1:9222)

const appUrl = process.env.RUX_URL ?? "http://127.0.0.1:4173";
const cdpUrl = process.env.CDP_URL ?? "http://127.0.0.1:9222";

const target = await (
  await fetch(`${cdpUrl}/json/new?${encodeURIComponent(appUrl)}`, { method: "PUT" })
).json();

const socket = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  socket.onopen = resolve;
  socket.onerror = reject;
});

let nextId = 0;
const pending = new Map();
socket.onmessage = (event) => {
  const message = JSON.parse(event.data);
  if (message.id && pending.has(message.id)) {
    pending.get(message.id)(message);
    pending.delete(message.id);
  }
};

function send(method, params = {}) {
  return new Promise((resolve) => {
    const id = ++nextId;
    pending.set(id, resolve);
    socket.send(JSON.stringify({ id, method, params }));
  });
}

const expression = String.raw`
(async () => {
  const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const waitFor = async (fn, label) => {
    for (let i = 0; i < 150; i++) {
      const value = fn();
      if (value) return value;
      await sleep(100);
    }
    throw new Error("timeout waiting for " + label);
  };
  const expect = (actual, expected, label) => {
    if (actual !== expected) {
      throw new Error(label + ": expected " + expected + ", got " + actual);
    }
  };
  const log = [];
  const badge = () => document.querySelector(".badge").innerText.trim();
  const counterValue = () => document.querySelector(".stat strong").innerText.trim();

  await waitFor(() => document.querySelector(".topbar"), "shell");
  expect(badge(), "counter = 0", "initial badge");
  log.push("shell mounted: " + badge());

  document.querySelector('a[href="/counter"]').click();
  await waitFor(() => document.querySelector(".stat strong"), "counter page");
  expect(counterValue(), "0", "initial counter");
  log.push("counter chunk mounted: value=" + counterValue());

  const buttons = document.querySelectorAll(".panel button");
  buttons[0].click();
  buttons[0].click();
  await sleep(300);
  expect(counterValue(), "2", "counter after +1 twice");
  expect(badge(), "counter = 2", "badge after +1 twice");
  log.push("increment: value=" + counterValue() + ", badge=" + badge());

  const input = document.querySelector("#name");
  input.value = "Benza";
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await sleep(300);
  const greeting = document.querySelectorAll(".panel p")[0].innerText.trim();
  expect(greeting, "Hello, Benza!", "greeting");
  log.push("input event: " + greeting);

  document.querySelector('a[href="/"]').click();
  await waitFor(() => document.querySelector(".hero"), "home page");
  expect(badge(), "counter = 2", "badge after leaving counter page");
  log.push("navigated home, state survives: " + badge());

  document.querySelector('a[href="/counter"]').click();
  await waitFor(() => document.querySelector(".stat strong"), "counter page again");
  expect(counterValue(), "2", "counter after remount");
  expect(document.querySelector("#name").value, "Benza", "name after remount");
  log.push("remounted chunk: value=" + counterValue() + ", input=" + document.querySelector("#name").value);

  return log.join("\n");
})()
`;

const response = await send("Runtime.evaluate", {
  expression,
  awaitPromise: true,
  returnByValue: true,
});

socket.close();

if (response.result?.exceptionDetails) {
  console.error("E2E FAILED");
  console.error(response.result.exceptionDetails.exception?.description ?? JSON.stringify(response.result.exceptionDetails));
  process.exit(1);
}

console.log(response.result.result.value);
console.log("E2E PASSED");
