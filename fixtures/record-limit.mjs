// Records what a real CLI prints when it is refused with a usage limit.
// The CLI talks to a made-up HTTP server on 127.0.0.1 that answers 429, with a made-up key and an empty home folder.
// Safety: no real account or key is used, and nothing leaves the computer except what the CLI itself does.
// The environment is built from a small list of variables, so the real keys and logins of the user never reach the CLI. Keep it so.
// Usage: node fixtures/record-limit.mjs <case> <path to the CLI> <output file>

import http from "node:http";
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";

const PASS_THROUGH = ["PATH", "SYSTEMROOT", "SystemRoot", "TEMP", "TMP", "COMSPEC", "PATHEXT", "WINDIR", "PROGRAMFILES", "ProgramData"];
const TIME_LIMIT_MS = { claude: 80000, codex: 45000, opencode: 50000 };
const CASES = {
  "claude-plan": () => recordClaude("plan"),
  "claude-key": () => recordClaude("key"),
  "codex-exec": () => recordCodex("exec"),
  "codex-app-server": () => recordCodex("app-server"),
  "opencode-quota": () => recordOpenCode("quota"),
  "opencode-rate": () => recordOpenCode("rate"),
};
const [caseName, cliPath, outFile] = process.argv.slice(2);
if (!CASES[caseName] || !cliPath || !outFile) {
  console.error("usage: node fixtures/record-limit.mjs <case> <path to the CLI> <output file>");
  console.error(`cases: ${Object.keys(CASES).join(", ")}`);
  process.exit(2);
}

const tempHomes = [];
const resetAt = () => Math.floor(Date.now() / 1000) + 3 * 3600;

// Empty home with a work folder inside it, and the only environment the CLI gets.
function makeHome() {
  const home = mkdtempSync(path.join(os.tmpdir(), "mandor-record-"));
  tempHomes.push(home);
  const work = path.join(home, "work");
  mkdirSync(work);
  const env = {};
  for (const key of PASS_THROUGH) {
    if (process.env[key]) env[key] = process.env[key];
  }
  Object.assign(env, { USERPROFILE: home, HOME: home, APPDATA: home, LOCALAPPDATA: home });
  return { home, work, env };
}

// Made-up server on a free port, closed when use() ends.
async function withServer(handle, use) {
  const server = http.createServer(handle);
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  try {
    return await use(server);
  } finally {
    server.closeAllConnections();
    server.close();
  }
}

// Ends only our own child, with its process tree on Windows.
function killTree(child) {
  if (process.platform === "win32") {
    spawn("taskkill", ["/PID", String(child.pid), "/T", "/F"]);
  } else {
    child.kill();
  }
}

function run(args, { cwd, env, timeLimitMs, start, onStdout }) {
  return new Promise((resolve, reject) => {
    const child = spawn(cliPath, args, { cwd, env, stdio: ["pipe", "pipe", "ignore"] });
    let stdout = "";
    let timedOut = false;
    const timer = setTimeout(() => {
      timedOut = true;
      killTree(child);
    }, timeLimitMs);
    child.stdout.on("data", (chunk) => {
      stdout += chunk;
      if (onStdout) onStdout(stdout, child);
    });
    child.on("error", (error) => {
      clearTimeout(timer);
      reject(error);
    });
    child.on("close", (code) => {
      clearTimeout(timer);
      resolve({ code, stdout, timedOut });
    });
    start(child);
  });
}

async function recordClaude(mode) {
  const { work, env } = makeHome();
  const counter = { requests: 0 };
  const reset = resetAt();
  const handle = (req, res) => {
    req.resume();
    req.on("end", () => {
      if (!req.url.includes("/v1/messages")) {
        res.writeHead(404, { "content-type": "application/json" });
        res.end("{}");
        return;
      }
      counter.requests++;
      const headers = { "content-type": "application/json" };
      if (mode === "plan") {
        Object.assign(headers, { "anthropic-ratelimit-unified-status": "rejected", "anthropic-ratelimit-unified-reset": String(reset), "anthropic-ratelimit-unified-representative-claim": "five_hour", "anthropic-ratelimit-unified-overage-status": "rejected", "anthropic-ratelimit-unified-overage-disabled-reason": "org_level_disabled" });
      } else {
        Object.assign(headers, { "retry-after": "1", "x-should-retry": "false" });
      }
      res.writeHead(429, headers);
      res.end(JSON.stringify({ type: "error", error: { type: "rate_limit_error", message: "This request would exceed your account's rate limit. Please try again later." }, request_id: "req_made_up" }));
    });
  };
  return withServer(handle, async (server) => {
    const auth = mode === "plan" ? { CLAUDE_CODE_OAUTH_TOKEN: "sk-ant-oat01-made-up" } : { ANTHROPIC_API_KEY: "sk-ant-api03-made-up" };
    const claudeEnv = Object.assign({}, env, auth, {
      CLAUDE_CONFIG_DIR: env.HOME,
      ANTHROPIC_BASE_URL: `http://127.0.0.1:${server.address().port}`,
      CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1",
      DISABLE_AUTOUPDATER: "1",
      CLAUDE_CODE_MAX_RETRIES: "1",
    });
    const args = ["-p", "--output-format", "stream-json", "--verbose", "--strict-mcp-config", "--model", "sonnet"];
    const start = (child) => child.stdin.end("Say hello.");
    const result = await run(args, { cwd: work, env: claudeEnv, timeLimitMs: TIME_LIMIT_MS.claude, start });
    return { ...result, requests: counter.requests };
  });
}

async function recordCodex(mode) {
  const { work, env } = makeHome();
  const counter = { requests: 0 };
  const reset = resetAt();
  const handle = (req, res) => {
    req.resume();
    req.on("end", () => {
      counter.requests++;
      res.writeHead(429, { "content-type": "application/json", "x-codex-active-limit": "codex", "x-codex-primary-used-percent": "100", "x-codex-primary-window-minutes": "300", "x-codex-primary-reset-at": String(reset), "x-codex-secondary-used-percent": "41", "x-codex-secondary-window-minutes": "10080", "x-codex-secondary-reset-at": String(reset + 400000) });
      res.end(JSON.stringify({ error: { type: "usage_limit_reached", message: "The usage limit has been reached", plan_type: "plus", resets_at: reset } }));
    });
  };
  return withServer(handle, async (server) => {
    server.on("upgrade", (req, socket) => socket.destroy());
    const url = `http://127.0.0.1:${server.address().port}/v1`;
    const cfg = ["-c", "model_provider=mock", "-c", `model_providers.mock={name="mock",base_url="${url}",wire_api="responses",env_key="MOCK_KEY",request_max_retries=0,stream_max_retries=0}`, "-c", "analytics.enabled=false", "-c", "check_for_update_on_startup=false"];
    const codexEnv = Object.assign({}, env, { CODEX_HOME: env.HOME, MOCK_KEY: "made-up" });
    const args = mode === "exec" ? ["exec", "--json", "--skip-git-repo-check", "-s", "read-only", ...cfg, "Say hello."] : ["app-server", ...cfg];
    const send = (child, message) => child.stdin.write(JSON.stringify(message) + "\n");
    let seen = 0;
    // app-server: handshake, thread, turn; stdin closes 700 ms after turn/completed.
    const onStdout = (out, child) => {
      if (mode === "exec") return;
      const lines = out.split("\n");
      for (; seen < lines.length - 1; seen++) {
        const message = JSON.parse(lines[seen]);
        if (message.id === 1) {
          send(child, { method: "initialized" });
          send(child, { id: 3, method: "thread/start", params: { cwd: work, approvalPolicy: "never", sandbox: "read-only" } });
        }
        if (message.id === 3 && message.result) {
          send(child, { id: 4, method: "turn/start", params: { threadId: message.result.thread.id, input: [{ type: "text", text: "Say hello." }] } });
        }
        if (message.method === "turn/completed") setTimeout(() => child.stdin.end(), 700);
      }
    };
    const start = (child) => {
      if (mode === "exec") {
        child.stdin.end();
        return;
      }
      send(child, { id: 1, method: "initialize", params: { clientInfo: { name: "mandor", version: "0" }, capabilities: {} } });
    };
    const result = await run(args, { cwd: work, env: codexEnv, timeLimitMs: TIME_LIMIT_MS.codex, start, onStdout });
    return { ...result, requests: counter.requests };
  });
}

async function recordOpenCode(kind) {
  const { home, work, env } = makeHome();
  const counter = { requests: 0 };
  const bodies = {
    quota: { error: { message: "You exceeded your current quota, please check your plan and billing details.", type: "insufficient_quota", param: null, code: "insufficient_quota" } },
    rate: { error: { message: "Rate limit reached for requests", type: "requests", param: null, code: "rate_limit_exceeded" } },
  };
  const handle = (req, res) => {
    req.resume();
    req.on("end", () => {
      counter.requests++;
      res.writeHead(429, { "content-type": "application/json", ...(kind === "rate" ? { "retry-after": "3600" } : {}) });
      res.end(JSON.stringify(bodies[kind]));
    });
  };
  return withServer(handle, async (server) => {
    const sub = (name) => {
      const dir = path.join(home, name);
      mkdirSync(dir, { recursive: true });
      return dir;
    };
    const url = `http://127.0.0.1:${server.address().port}/v1`;
    const openCodeEnv = Object.assign({}, env, {
      APPDATA: sub("ad"), LOCALAPPDATA: sub("lad"), XDG_CONFIG_HOME: sub("c"), XDG_DATA_HOME: sub("d"), XDG_STATE_HOME: sub("s"), XDG_CACHE_HOME: sub("k"),
      OPENCODE_DB: ":memory:", OPENCODE_DISABLE_PROJECT_CONFIG: "1", OPENCODE_DISABLE_AUTOUPDATE: "1", OPENAI_API_KEY: "sk-made-up",
      OPENCODE_CONFIG_CONTENT: JSON.stringify({ provider: { openai: { options: { baseURL: url } } } }),
    });
    const args = ["run", "--format", "json", "--agent", "plan", "--model", "openai/gpt-5.2"];
    const start = (child) => child.stdin.end("Say hello.");
    const result = await run(args, { cwd: work, env: openCodeEnv, timeLimitMs: TIME_LIMIT_MS.opencode, start });
    return { ...result, requests: counter.requests };
  });
}

async function main() {
  try {
    const result = await CASES[caseName]();
    writeFileSync(outFile, result.stdout);
    console.log(`exit code: ${result.code}`);
    console.log(`requests: ${result.requests}`);
    console.log(`time limit ended it: ${result.timedOut ? "yes" : "no"}`);
  } finally {
    for (const dir of tempHomes) rmSync(dir, { recursive: true, force: true });
  }
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
