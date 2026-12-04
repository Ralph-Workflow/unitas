import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const DEFAULT_MIN_FRAMES = 60;
const DEFAULT_TIMEOUT_SECONDS = 30;
const POLL_INTERVAL_MS = 25;
const CHROME_START_TIMEOUT_MS = 20000;
const CHROME_STOP_TIMEOUT_MS = 2000;
const INPUT_SETTLE_MS = 2000;
const POINTER_SETTLE_MS = 2000;
const POINTER_TOLERANCE_PIXELS = 4;
const PROFILER_SAMPLE_GAP_MS = 250;
const AUDIO_SETTLE_MS = 500;
const AUDIO_OBSERVE_MS = 3000;
const AUDIO_TONE_FREQUENCY_HZ = 55;
const AUDIO_WRONG_TONE_FREQUENCY_HZ = 875;
const SPACE_KEY_CODE = 32;
const MOVE_KEY_CODE = 68;
const MOVE_KEY = "d";
const MOVE_KEY_NAME = "KeyD";
const GAMEPLAY_FRAMES = 60;
// The packaged game scripts log this when the dash input reaches them.
const DASH_MARKER = "Dash fired";
const DASH_MARKER_TIMEOUT_MS = 2000;
const MOVE_KEY_PARAMS = {
  key: MOVE_KEY,
  code: MOVE_KEY_NAME,
  windowsVirtualKeyCode: MOVE_KEY_CODE,
  nativeVirtualKeyCode: MOVE_KEY_CODE,
};
const CANVAS_ID = "unitas-canvas";
const INPUT_MODE_TRUSTED = "cdp-trusted";
const INPUT_MODE_UNTRUSTED = "synthetic-untrusted";
const INPUT_MODE_NONE = "none";
const NAVIGATION_TIMEOUT_MS = 20000;
const PREFERENCE_WRITE_UNOBSERVED = -1;
const PREFS_PROBE_KEY = "unity.WebLanePersistenceProbe";
const PREFS_PROBE_VALUE = "web-lane-persistence-probe";
const IDENTITY_FILE_PATH = "/unity_identity.txt";
const LANE_IDENTITY_PATH = "/__lane/prefs-identity";
const OTHER_IDENTITY_SUFFIX = "-web-lane-other";
const OTHER_PROBE_VALUE = "web-lane-identity-other-probe";
const PREFS_FAILURE_PERMISSION_DENIED = 2;
// The engine's mouse buttons in browser order: the browser button index and
// the "buttons" bitmask the browser expects while the button is held.
const MOUSE_BUTTONS = [
  { button: "left", index: 0, buttons: 1 },
  { button: "middle", index: 1, buttons: 4 },
  { button: "right", index: 2, buttons: 2 },
];
// The engine's input mask bits: a held mouse button reads back as STATE_DOWN.
const MOUSE_STATE_DOWN = 1;
const MOUSE_STATE_PRESSED = 2;
// The packaged web host publishes its device and focus facts on the console
// channel the lane already reads; the driver watches that channel for them.
const SCENE_FACTS_PREFIX = "unitas-scene-facts ";
const GAMEPAD_BUTTON_INDEX = 0;
const GAMEPAD_AXIS_INDEX = 0;
const GAMEPAD_AXIS_VALUE = 0.75;
const SCENE_FACT_TIMEOUT_MS = 4000;
const PAUSE_FACT_TIMEOUT_MS = 2000;
const EMPTY_STATE = {
  present: false,
  booted: false,
  frameCount: 0,
  error: null,
  now: 0,
  keyState: null,
  nativeProfilerMs: null,
  presentStatus: null,
  bodyMotionFrames: null,
  lastPointer: null,
};
const CHROME_CANDIDATES = ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"];
// The oracle measures the engine's real output: it patches the global
// AudioContext constructor before the engine boots, taps the mixed output with
// an AnalyserNode and publishes one energy tick every 50 ms.
const AUDIO_TAP_SCRIPT = [
  "(() => {",
  "  const tickIntervalMs = 50;",
  "  const maxTicks = 4000;",
  `  const expectedHz = ${AUDIO_TONE_FREQUENCY_HZ};`,
  `  const wrongHz = ${AUDIO_WRONG_TONE_FREQUENCY_HZ};`,
  "  const tap = {",
  "    installed: true,",
  "    constructorFound: false,",
  "    contexts: 0,",
  "    sampleRate: 0,",
  "    state: 'none',",
  "    errors: [],",
  "    ticks: [],",
  "  };",
  "  window.__unitasAudioTap = tap;",
  "  const native = window.AudioContext || window.webkitAudioContext;",
  "  if (typeof native !== 'function') {",
  "    tap.errors.push('the page exposes no AudioContext constructor');",
  "    return;",
  "  }",
  "  tap.constructorFound = true;",
  "  const analysers = [];",
  "  const toneEnergy = (samples, sampleRate, frequencyHz) => {",
  "    if (!samples || samples.length === 0 || !(sampleRate > 0)) {",
  "      return 0;",
  "    }",
  "    const omega = 2 * Math.PI * frequencyHz / sampleRate;",
  "    const coefficient = 2 * Math.cos(omega);",
  "    let sPrev = 0;",
  "    let sPrev2 = 0;",
  "    for (let index = 0; index < samples.length; index += 1) {",
  "      const next = samples[index] + coefficient * sPrev - sPrev2;",
  "      sPrev2 = sPrev;",
  "      sPrev = next;",
  "    }",
  "    const power = sPrev2 * sPrev2 + sPrev * sPrev - coefficient * sPrev * sPrev2;",
  "    return Math.sqrt(Math.max(power, 0)) / samples.length;",
  "  };",
  "  const instrument = (context) => {",
  "    tap.contexts += 1;",
  "    const entry = { analyser: null, data: null };",
  "    try {",
  "      const analyser = context.createAnalyser();",
  "      analyser.fftSize = 2048;",
  "      analyser.smoothingTimeConstant = 0;",
  "      analyser.connect(context.destination);",
  "      Object.defineProperty(context, 'destination', {",
  "        configurable: true,",
  "        get: () => analyser,",
  "      });",
  "      entry.analyser = analyser;",
  "      entry.data = new Float32Array(analyser.fftSize);",
  "    } catch (error) {",
  "      tap.errors.push('the analyser tap failed: ' + String(error));",
  "    }",
  "    analysers.push(entry);",
  "  };",
  "  const patch = (name) => {",
  "    const original = window[name];",
  "    if (typeof original !== 'function') {",
  "      return;",
  "    }",
  "    const Patched = function (...args) {",
  "      const context = new original(...args);",
  "      instrument(context);",
  "      return context;",
  "    };",
  "    Patched.prototype = original.prototype;",
  "    Object.setPrototypeOf(Patched, original);",
  "    window[name] = Patched;",
  "  };",
  "  patch('AudioContext');",
  "  patch('webkitAudioContext');",
  "  const sample = () => {",
  "    if (tap.ticks.length >= maxTicks) {",
  "      return;",
  "    }",
  "    let peak = 0;",
  "    let sum = 0;",
  "    let count = 0;",
  "    let tone = 0;",
  "    let wrongTone = 0;",
  "    for (const entry of analysers) {",
  "      if (entry.analyser === null) {",
  "        continue;",
  "      }",
  "      entry.analyser.getFloatTimeDomainData(entry.data);",
  "      for (let index = 0; index < entry.data.length; index += 1) {",
  "        const value = entry.data[index];",
  "        const magnitude = value < 0 ? -value : value;",
  "        if (magnitude > peak) {",
  "          peak = magnitude;",
  "        }",
  "        sum += value * value;",
  "        count += 1;",
  "      }",
  "      tap.sampleRate = entry.analyser.context.sampleRate;",
  "      tap.state = String(entry.analyser.context.state);",
  "      tone = Math.max(tone, toneEnergy(entry.data, tap.sampleRate, expectedHz));",
  "      wrongTone = Math.max(wrongTone, toneEnergy(entry.data, tap.sampleRate, wrongHz));",
  "    }",
  "    tap.ticks.push({",
  "      t: Math.round(performance.now()),",
  "      peak: peak,",
  "      rms: count > 0 ? Math.sqrt(sum / count) : 0,",
  "      tone: tone,",
  "      wrong_tone: wrongTone,",
  "      state: tap.state,",
  "    });",
  "  };",
  "  window.setInterval(sample, tickIntervalMs);",
  "})();",
].join("\n");
const STATE_EXPRESSION = [
  "(() => {",
  "  const state = window.__unitas;",
  "  const now = typeof performance === 'undefined' ? 0 : performance.now();",
  "  if (!state) {",
  "    return JSON.stringify({ present: false, now });",
  "  }",
  "  const number = (value) => (typeof value === 'number' && Number.isFinite(value) ? value : null);",
  "  const pointer = state.lastPointer;",
  "  const pointerPoint = pointer && typeof pointer === 'object' && number(pointer.x) !== null && number(pointer.y) !== null",
  "    ? { x: number(pointer.x), y: number(pointer.y) }",
  "    : null;",
  "  return JSON.stringify({",
  "    present: true,",
  "    booted: state.booted === true,",
  "    frameCount: Number(state.frameCount) || 0,",
  "    error: typeof state.error === 'string' ? state.error : null,",
  "    now,",
  "    keyState: number(state.keyState),",
  "    nativeProfilerMs: number(state.nativeProfilerMs),",
  "    presentStatus: number(state.presentStatus),",
  "    lastPointer: pointerPoint,",
  "    bodyMotionFrames: number(state.bodyMotionFrames),",
  "  });",
  "})()",
].join("\n");
const INPUT_STATE_EXPRESSION = [
  "(() => {",
  "  const state = window.__unitas;",
  "  if (!state) {",
  "    return JSON.stringify({ present: false });",
  "  }",
  "  const buttons = Array.isArray(state.mouseButtons) ? state.mouseButtons : null;",
  "  const read = (index) => {",
  "    if (!buttons || index >= buttons.length) { return null; }",
  "    const value = buttons[index];",
  "    return typeof value === 'number' && Number.isFinite(value) ? value : null;",
  "  };",
  "  const failureReason = typeof state.prefsLoadFailureReason === 'number'",
  "    && Number.isFinite(state.prefsLoadFailureReason) ? state.prefsLoadFailureReason : null;",
  "  return JSON.stringify({",
  "    present: true,",
  "    booted: state.booted === true,",
  "    frameCount: Number(state.frameCount) || 0,",
  "    prefsLoaded: state.prefsLoaded === true,",
  "    prefsLoadFailureReason: failureReason,",
  "    mouseButtons: [read(0), read(1), read(2)],",
  "    hasSetPreference: typeof state.setPreference === 'function',",
  "    hasGetPreference: typeof state.getPreference === 'function',",
  "  });",
  "})()",
].join("\n");
const IDENTITY_FILE_EXPRESSION = [
  "(async () => {",
  "  try {",
  `    const response = await fetch(${JSON.stringify(IDENTITY_FILE_PATH)}, { cache: 'no-store' });`,
  "    if (!response.ok) {",
  "      return JSON.stringify({ present: false, status: response.status });",
  "    }",
  "    const text = await response.text();",
  "    const values = {};",
  "    for (const line of String(text).split('\\n')) {",
  "      const trimmed = line.trim();",
  "      if (trimmed.length === 0) { continue; }",
  "      const index = trimmed.indexOf('=');",
  "      if (index > 0) { values[trimmed.slice(0, index)] = trimmed.slice(index + 1); }",
  "    }",
  "    return JSON.stringify({",
  "      present: true,",
  "      company: typeof values.company === 'string' ? values.company : '',",
  "      product: typeof values.product === 'string' ? values.product : '',",
  "    });",
  "  } catch (error) {",
  "    return JSON.stringify({ present: false, error: String(error) });",
  "  }",
  "})()",
].join("\n");
// The lane owns the browser gamepad: the page never sees real hardware in
// headless Chrome, so the driver installs one connected pad the managed host
// can read, and mutates it between frames to prove button and axis state.
const GAMEPAD_FIXTURE_SCRIPT = [
  "(() => {",
  "  const buttons = [];",
  "  for (let index = 0; index < 16; index += 1) {",
  "    buttons.push({ pressed: false, touched: false, value: 0 });",
  "  }",
  "  const pad = {",
  "    id: 'unitas-web-lane-gamepad',",
  "    index: 0,",
  "    connected: true,",
  "    mapping: 'standard',",
  "    timestamp: 0,",
  "    axes: [0, 0, 0, 0],",
  "    buttons,",
  "    vibrationActuator: {",
  "      type: 'dual-rumble',",
  "      playEffect: () => Promise.resolve('complete'),",
  "      reset: () => Promise.resolve('complete'),",
  "    },",
  "  };",
  "  window.__unitasGamepad = { pad };",
  "  const gamepads = () => {",
  "    const fixture = window.__unitasGamepad;",
  "    if (!fixture || !fixture.pad.connected) {",
  "      return [];",
  "    }",
  "    fixture.pad.timestamp = Date.now();",
  "    return [fixture.pad];",
  "  };",
  "  Object.defineProperty(navigator, 'getGamepads', { configurable: true, value: gamepads });",
  "  Object.defineProperty(navigator, 'webkitGetGamepads', { configurable: true, value: gamepads });",
  "})();",
].join("\n");
const BLOCKED_STORAGE_SCRIPT = [
  "(() => {",
  "  const denied = (message) => {",
  "    const error = new Error(message);",
  "    error.name = 'SecurityError';",
  "    throw error;",
  "  };",
  "  const stub = {",
  "    get length() { return 0; },",
  "    key: () => null,",
  "    getItem: () => denied('the browser storage refused the read'),",
  "    setItem: () => denied('the browser storage refused the write'),",
  "    removeItem: () => denied('the browser storage refused the removal'),",
  "    clear: () => denied('the browser storage refused the clear'),",
  "  };",
  "  Object.defineProperty(window, 'localStorage', {",
  "    configurable: true,",
  "    get: () => stub,",
  "  });",
  "})();",
].join("\n");

function laneIdentityExpression(company, product) {
  const query =
    company === null
      ? ""
      : `?company=${encodeURIComponent(company)}&product=${encodeURIComponent(product)}`;
  return [
    "(async () => {",
    "  try {",
    `    const response = await fetch(${JSON.stringify(LANE_IDENTITY_PATH + query)}, { cache: 'no-store' });`,
    "    if (!response.ok) {",
    "      return JSON.stringify({ present: false, status: response.status });",
    "    }",
    "    const text = await response.text();",
    "    let parsed = null;",
    "    try { parsed = JSON.parse(text); } catch { parsed = null; }",
    "    const company = parsed && typeof parsed.company === 'string' ? parsed.company : '';",
    "    const product = parsed && typeof parsed.product === 'string' ? parsed.product : '';",
    "    return JSON.stringify({ present: true, company, product });",
    "  } catch (error) {",
    "    return JSON.stringify({ present: false, error: String(error) });",
    "  }",
    "})()",
  ].join("\n");
}

function sleep(milliseconds) {
  return new Promise((resolve) => {
    setTimeout(resolve, milliseconds);
  });
}

function parseArgs(argv) {
  const options = {
    url: "",
    screenshot: "",
    consoleLog: "",
    chrome: "",
    minFrames: DEFAULT_MIN_FRAMES,
    timeoutSeconds: DEFAULT_TIMEOUT_SECONDS,
  };
  for (let index = 0; index < argv.length; index += 1) {
    const argument = argv[index];
    const value = () => {
      index += 1;
      const taken = argv[index];
      if (taken === undefined) {
        throw new Error(`missing value for ${argument}`);
      }
      return taken;
    };
    if (argument === "--url") {
      options.url = value();
    } else if (argument === "--screenshot") {
      options.screenshot = value();
    } else if (argument === "--console-log") {
      options.consoleLog = value();
    } else if (argument === "--chrome") {
      options.chrome = value();
    } else if (argument === "--min-frames") {
      options.minFrames = Number.parseInt(value(), 10);
    } else if (argument === "--timeout-seconds") {
      options.timeoutSeconds = Number.parseInt(value(), 10);
    } else {
      throw new Error(`unknown argument ${argument}`);
    }
  }
  if (!options.url) {
    throw new Error("--url is required");
  }
  if (!Number.isFinite(options.minFrames) || options.minFrames < 1) {
    throw new Error("--min-frames must be a positive number");
  }
  if (!Number.isFinite(options.timeoutSeconds) || options.timeoutSeconds < 1) {
    throw new Error("--timeout-seconds must be a positive number");
  }
  return options;
}

function resolveChrome(explicit) {
  if (explicit) {
    if (existsSync(explicit)) {
      return { path: explicit, reason: "" };
    }
    return { path: "", reason: `the Chrome binary ${explicit} does not exist` };
  }
  const fromEnvironment = process.env.CHROME_PATH ?? "";
  if (fromEnvironment) {
    if (existsSync(fromEnvironment)) {
      return { path: fromEnvironment, reason: "" };
    }
    return {
      path: "",
      reason: `CHROME_PATH points at ${fromEnvironment}, which does not exist`,
    };
  }
  for (const candidate of CHROME_CANDIDATES) {
    if (existsSync(candidate)) {
      return { path: candidate, reason: "" };
    }
  }
  return {
    path: "",
    reason:
      "no Chrome binary was found: set CHROME_PATH to a Chrome executable, " +
      `or install ${CHROME_CANDIDATES[0]}`,
  };
}

function chromeArguments(userDataDir) {
  return [
    "--headless=new",
    "--remote-debugging-port=0",
    `--user-data-dir=${userDataDir}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-default-apps",
    "--disable-extensions",
    "--disable-sync",
    "--window-size=1280,720",
    "about:blank",
  ];
}

class DevtoolsClient {
  constructor(endpoint) {
    this.endpoint = endpoint;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = [];
    this.socket = null;
  }

  async connect() {
    const socket = new WebSocket(this.endpoint);
    this.socket = socket;
    await new Promise((resolve, reject) => {
      socket.addEventListener("open", () => resolve(), { once: true });
      socket.addEventListener(
        "error",
        () => reject(new Error("the DevTools websocket failed to open")),
        { once: true },
      );
    });
    socket.addEventListener("message", (event) => {
      this.handleMessage(event.data);
    });
  }

  handleMessage(data) {
    let message;
    try {
      message = JSON.parse(data);
    } catch {
      return;
    }
    if (typeof message.id === "number") {
      const entry = this.pending.get(message.id);
      if (entry === undefined) {
        return;
      }
      this.pending.delete(message.id);
      if (message.error) {
        entry.reject(new Error(String(message.error.message ?? "unknown DevTools error")));
      } else {
        entry.resolve(message.result ?? {});
      }
      return;
    }
    for (const listener of this.listeners) {
      listener(message);
    }
  }

  on(listener) {
    this.listeners.push(listener);
  }

  send(method, params = {}, sessionId = "") {
    const id = this.nextId;
    this.nextId += 1;
    const payload = { id, method, params };
    if (sessionId) {
      payload.sessionId = sessionId;
    }
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.socket.send(JSON.stringify(payload));
    });
  }

  close() {
    if (this.socket === null) {
      return;
    }
    try {
      this.socket.close();
    } catch {
      return;
    }
  }
}

async function readEndpoint(chromeProcess, userDataDir) {
  const portFile = join(userDataDir, "DevToolsActivePort");
  const deadline = Date.now() + CHROME_START_TIMEOUT_MS;
  while (Date.now() < deadline) {
    if (chromeProcess.exitCode !== null) {
      throw new Error(
        `Chrome exited with code ${chromeProcess.exitCode} before it published a DevTools endpoint`,
      );
    }
    if (existsSync(portFile)) {
      const lines = readFileSync(portFile, "utf8").split("\n");
      const port = Number.parseInt(lines[0] ?? "", 10);
      const path = (lines[1] ?? "").trim();
      if (Number.isFinite(port) && port > 0 && path) {
        return `ws://127.0.0.1:${port}${path}`;
      }
    }
    await sleep(POLL_INTERVAL_MS);
  }
  throw new Error(
    `Chrome published no DevTools endpoint within ${CHROME_START_TIMEOUT_MS} ms`,
  );
}

function argumentText(argument) {
  if (argument === null || argument === undefined) {
    return "";
  }
  if (argument.type === "string") {
    return argument.value;
  }
  if ("value" in argument) {
    return JSON.stringify(argument.value);
  }
  return argument.description ?? argument.className ?? argument.type;
}

function collectPageEvents(message, sessionId, consoleMessages, consoleErrors, exceptions) {
  if (message.sessionId !== sessionId) {
    return;
  }
  if (message.method === "Runtime.consoleAPICalled") {
    const type = String(message.params?.type ?? "log");
    const text = (message.params?.args ?? []).map(argumentText).join(" ");
    consoleMessages.push({ type, text });
    if (type === "error" || type === "assert") {
      consoleErrors.push({ type, text });
    }
    return;
  }
  if (message.method === "Runtime.exceptionThrown") {
    const details = message.params?.exceptionDetails ?? {};
    const described = details.exception?.description ?? details.text ?? "unknown exception";
    exceptions.push(String(described));
  }
}

async function readPageState(client, sessionId) {
  const evaluation = await client.send(
    "Runtime.evaluate",
    { expression: STATE_EXPRESSION, returnByValue: true },
    sessionId,
  );
  const raw = evaluation?.result?.value;
  if (typeof raw !== "string") {
    return { ...EMPTY_STATE };
  }
  try {
    const parsed = JSON.parse(raw);
    return {
      present: parsed.present === true,
      booted: parsed.booted === true,
      frameCount: Number(parsed.frameCount) || 0,
      error: typeof parsed.error === "string" ? parsed.error : null,
      now: Number(parsed.now) || 0,
      keyState: typeof parsed.keyState === "number" ? parsed.keyState : null,
      nativeProfilerMs:
        typeof parsed.nativeProfilerMs === "number" ? parsed.nativeProfilerMs : null,
      presentStatus: typeof parsed.presentStatus === "number" ? parsed.presentStatus : null,
      bodyMotionFrames: typeof parsed.bodyMotionFrames === "number" ? parsed.bodyMotionFrames : null,
      lastPointer:
        parsed.lastPointer &&
        typeof parsed.lastPointer.x === "number" &&
        typeof parsed.lastPointer.y === "number"
          ? { x: parsed.lastPointer.x, y: parsed.lastPointer.y }
          : null,
    };
  } catch {
    return { ...EMPTY_STATE };
  }
}

async function waitForKeyState(client, sessionId, wanted) {
  const deadline = Date.now() + INPUT_SETTLE_MS;
  let state = await readPageState(client, sessionId);
  while (state.keyState !== wanted && Date.now() < deadline) {
    await sleep(POLL_INTERVAL_MS);
    state = await readPageState(client, sessionId);
  }
  return state.keyState;
}

function dispatchTrustedSpace(client, sessionId, type) {
  const params = {
    type,
    key: " ",
    code: "Space",
    windowsVirtualKeyCode: SPACE_KEY_CODE,
    nativeVirtualKeyCode: SPACE_KEY_CODE,
  };
  if (type === "keyDown") {
    params.text = " ";
    params.unmodifiedText = " ";
  }
  return client.send("Input.dispatchKeyEvent", params, sessionId);
}

function dispatchSyntheticSpace(client, sessionId, type) {
  const expression =
    `window.dispatchEvent(new KeyboardEvent(${JSON.stringify(type)}, ` +
    `{ key: " ", code: "Space", keyCode: ${SPACE_KEY_CODE}, bubbles: true }))`;
  return client.send("Runtime.evaluate", { expression }, sessionId);
}

async function driveTrustedKey(client, sessionId) {
  await dispatchTrustedSpace(client, sessionId, "keyDown");
  const down = await waitForKeyState(client, sessionId, 1);
  await dispatchTrustedSpace(client, sessionId, "keyUp");
  const up = await waitForKeyState(client, sessionId, 0);
  return { down, up };
}

async function driveSyntheticKey(client, sessionId) {
  await dispatchSyntheticSpace(client, sessionId, "keydown");
  const down = await waitForKeyState(client, sessionId, 1);
  await dispatchSyntheticSpace(client, sessionId, "keyup");
  const up = await waitForKeyState(client, sessionId, 0);
  return { down, up };
}

async function driveInput(client, sessionId, observations) {
  observations.input.before = (await readPageState(client, sessionId)).keyState;
  try {
    await client.send("Emulation.setFocusEmulationEnabled", { enabled: true }, sessionId);
    const trusted = await driveTrustedKey(client, sessionId);
    observations.input.mode = INPUT_MODE_TRUSTED;
    observations.input.down = trusted.down;
    observations.input.up = trusted.up;
    if (trusted.down === 1 && trusted.up === 0) {
      return;
    }
  } catch (error) {
    observations.input.note = `the trusted key dispatch failed: ${error.message}`;
  }
  try {
    await dispatchTrustedSpace(client, sessionId, "keyUp");
    const synthetic = await driveSyntheticKey(client, sessionId);
    observations.input.mode = INPUT_MODE_UNTRUSTED;
    observations.input.down = synthetic.down;
    observations.input.up = synthetic.up;
  } catch (error) {
    observations.input.note += ` the untrusted fallback failed: ${error.message}`;
  }
}

async function waitAnimationFrames(client, sessionId, count) {
  const expression = `new Promise((resolve) => {
    let remaining = ${Math.max(1, Math.floor(count))};
    const step = () => {
      remaining -= 1;
      if (remaining <= 0) { resolve(true); return; }
      requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  })`;
  await client.send("Runtime.evaluate", { expression, awaitPromise: true }, sessionId);
}

async function driveGameplayInput(client, sessionId, observations, consoleMessages) {
  const beforeState = await readPageState(client, sessionId);
  observations.bodyMotionFramesBefore = beforeState.bodyMotionFrames;
  await client.send(
    "Input.dispatchKeyEvent",
    { type: "keyDown", text: MOVE_KEY, unmodifiedText: MOVE_KEY, ...MOVE_KEY_PARAMS },
    sessionId,
  );
  await waitAnimationFrames(client, sessionId, GAMEPLAY_FRAMES);
  await client.send("Input.dispatchKeyEvent", { type: "keyUp", ...MOVE_KEY_PARAMS }, sessionId);
  await dispatchTrustedSpace(client, sessionId, "keyDown");
  await dispatchTrustedSpace(client, sessionId, "keyUp");
  await waitAnimationFrames(client, sessionId, 5);
  const afterState = await readPageState(client, sessionId);
  observations.bodyMotionFramesAfter = afterState.bodyMotionFrames;
  observations.dashMarkerSeen = await waitForDashMarker(consoleMessages);
}

async function waitForDashMarker(consoleMessages) {
  const seen = () => consoleMessages.some((entry) => entry.text.includes(DASH_MARKER));
  const deadline = Date.now() + DASH_MARKER_TIMEOUT_MS;
  while (!seen() && Date.now() < deadline) {
    await sleep(POLL_INTERVAL_MS);
  }
  return seen();
}

function sceneFactBool(facts, key) {
  const value = facts?.[key];
  if (value === true || value === 1) {
    return true;
  }
  if (value === false || value === 0) {
    return false;
  }
  return null;
}

function sceneFactCount(facts, key) {
  const value = facts?.[key];
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function sceneFactList(facts, key) {
  const value = facts?.[key];
  return Array.isArray(value) ? value : [];
}

// The newest scene-facts line the host published at or after the given index.
function latestSceneFacts(consoleMessages, since = 0) {
  for (let index = consoleMessages.length - 1; index >= since; index -= 1) {
    const text = consoleMessages[index]?.text;
    if (typeof text !== "string" || !text.startsWith(SCENE_FACTS_PREFIX)) {
      continue;
    }
    try {
      const payload = JSON.parse(text.slice(SCENE_FACTS_PREFIX.length));
      if (payload && typeof payload === "object") {
        return payload;
      }
    } catch {
      // A malformed facts line is skipped; the host republishes the facts.
    }
  }
  return null;
}

async function waitForSceneFacts(
  consoleMessages,
  since,
  matches,
  timeoutMs = SCENE_FACT_TIMEOUT_MS,
) {
  const deadline = Date.now() + timeoutMs;
  let facts = latestSceneFacts(consoleMessages, since);
  while (facts === null || !matches(facts)) {
    if (Date.now() >= deadline) {
      return facts;
    }
    await sleep(POLL_INTERVAL_MS);
    facts = latestSceneFacts(consoleMessages, since);
  }
  return facts;
}

async function installGamepadFixture(client, sessionId, observations) {
  try {
    await client.send(
      "Page.addScriptToEvaluateOnNewDocument",
      { source: GAMEPAD_FIXTURE_SCRIPT },
      sessionId,
    );
    observations.gamepad.fixture_installed = true;
  } catch (error) {
    observations.gamepad.note = `the gamepad fixture could not be installed: ${error.message}`;
  }
}

async function mutateGamepadFixture(client, sessionId, pressed, axisValue) {
  const expression = `(() => {
    const fixture = window.__unitasGamepad;
    if (!fixture) {
      return false;
    }
    const button = fixture.pad.buttons[${GAMEPAD_BUTTON_INDEX}];
    button.pressed = ${pressed ? "true" : "false"};
    button.touched = ${pressed ? "true" : "false"};
    button.value = ${pressed ? "1" : "0"};
    fixture.pad.axes[${GAMEPAD_AXIS_INDEX}] = ${axisValue};
    return true;
  })()`;
  const evaluation = await client.send(
    "Runtime.evaluate",
    { expression, returnByValue: true },
    sessionId,
  );
  return evaluation?.result?.value === true;
}

async function driveGamepad(client, sessionId, observations, consoleMessages) {
  const gamepad = observations.gamepad;
  const baseline = latestSceneFacts(consoleMessages);
  if (baseline === null) {
    gamepad.note = "the page published no scene facts; the gamepad probe needs the packaged host";
    return;
  }
  const since = consoleMessages.length;
  if (!(await mutateGamepadFixture(client, sessionId, true, GAMEPAD_AXIS_VALUE))) {
    gamepad.note = "the page carries no gamepad fixture to mutate";
    return;
  }
  const observed = await waitForSceneFacts(
    consoleMessages,
    since,
    (facts) =>
      sceneFactList(facts, "gamepad_buttons").length > 0 &&
      sceneFactList(facts, "gamepad_axes").length > 0,
  );
  const facts = observed ?? baseline;
  gamepad.connected = sceneFactBool(facts, "gamepad_connected");
  gamepad.buttons = sceneFactList(facts, "gamepad_buttons");
  gamepad.axes = sceneFactList(facts, "gamepad_axes");
  gamepad.button_observed = gamepad.buttons.length > 0;
  gamepad.axis_observed = gamepad.axes.length > 0;
  await mutateGamepadFixture(client, sessionId, false, 0);
}

// The headless page keeps its own focus, so the lane toggles the window focus
// with the blur and focus events the packaged host listens for; the CDP focus
// emulation cannot blur a headless page.
async function dispatchWindowFocusEvent(client, sessionId, type) {
  const expression = `(() => {
    const targets = [window, document];
    const canvas = document.getElementById(${JSON.stringify(CANVAS_ID)});
    if (canvas) {
      targets.push(canvas);
    }
    for (const target of targets) {
      try {
        target.dispatchEvent(new Event(${JSON.stringify(type)}));
      } catch (error) {
        // A target that refuses the event cannot be delivered to.
      }
    }
    return true;
  })()`;
  await client.send("Runtime.evaluate", { expression }, sessionId);
}

async function driveFocus(client, sessionId, observations, consoleMessages) {
  const focus = observations.focus;
  const baseline = latestSceneFacts(consoleMessages);
  if (baseline === null) {
    focus.note = "the page published no scene facts; the focus probe needs the packaged host";
    return;
  }
  focus.focus_delivered_count_before = sceneFactCount(baseline, "focus_delivered_count");
  focus.pause_delivered_count_before = sceneFactCount(baseline, "pause_delivered_count");
  const focusedSince = consoleMessages.length;
  await dispatchWindowFocusEvent(client, sessionId, "focus");
  const focused = await waitForSceneFacts(
    consoleMessages,
    focusedSince,
    (facts) => sceneFactBool(facts, "application_is_focused") === true,
  );
  focus.before = sceneFactBool(focused ?? baseline, "application_is_focused");
  const blurredSince = consoleMessages.length;
  await dispatchWindowFocusEvent(client, sessionId, "blur");
  const blurred = await waitForSceneFacts(
    consoleMessages,
    blurredSince,
    (facts) => sceneFactBool(facts, "application_is_focused") === false,
  );
  focus.blurred = sceneFactBool(blurred, "application_is_focused");
  if (focus.pause_delivered_count_before !== null) {
    const paused = await waitForSceneFacts(
      consoleMessages,
      blurredSince,
      (facts) =>
        (sceneFactCount(facts, "pause_delivered_count") ?? 0) >
        focus.pause_delivered_count_before,
      PAUSE_FACT_TIMEOUT_MS,
    );
    focus.pause_delivered_count = sceneFactCount(paused, "pause_delivered_count");
  }
  const refocusedSince = consoleMessages.length;
  await dispatchWindowFocusEvent(client, sessionId, "focus");
  const refocused = await waitForSceneFacts(
    consoleMessages,
    refocusedSince,
    (facts) =>
      sceneFactBool(facts, "application_is_focused") === true &&
      (sceneFactCount(facts, "focus_delivered_count") ?? 0) >
        (focus.focus_delivered_count_before ?? 0),
  );
  focus.after = sceneFactBool(refocused, "application_is_focused");
  focus.focus_delivered_count = sceneFactCount(refocused, "focus_delivered_count");
}

async function sampleProfiler(client, sessionId, observations) {
  observations.profilerFirst = (await readPageState(client, sessionId)).nativeProfilerMs;
  await sleep(PROFILER_SAMPLE_GAP_MS);
  observations.profilerSecond = (await readPageState(client, sessionId)).nativeProfilerMs;
}

function pointerTarget(geometry) {
  const left = Math.max(geometry.viewport.x, 0);
  const right = Math.min(
    geometry.viewport.x + geometry.viewport.width,
    geometry.viewportWidth,
  );
  const top = Math.max(geometry.viewport.y, 0);
  const bottom = Math.min(
    geometry.viewport.y + geometry.viewport.height,
    geometry.viewportHeight,
  );
  if (right <= left || bottom <= top) {
    return null;
  }
  return { x: (left + right) / 2, y: (top + bottom) / 2 };
}

function pointerCandidates(geometry, target) {
  const localX = target.x - geometry.viewport.x;
  const localY = target.y - geometry.viewport.y;
  const scaleX =
    geometry.viewport.width > 0 ? geometry.backingWidth / geometry.viewport.width : 1;
  const scaleY =
    geometry.viewport.height > 0 ? geometry.backingHeight / geometry.viewport.height : 1;
  return [
    { x: target.x, y: target.y },
    { x: localX, y: localY },
    { x: target.x + geometry.scrollX, y: target.y + geometry.scrollY },
    { x: localX * scaleX, y: localY * scaleY },
  ];
}

function pointerMatches(pointer, candidates) {
  if (!pointer) {
    return false;
  }
  return candidates.some(
    (candidate) =>
      Math.abs(pointer.x - candidate.x) <= POINTER_TOLERANCE_PIXELS &&
      Math.abs(pointer.y - candidate.y) <= POINTER_TOLERANCE_PIXELS,
  );
}

function pointerSettled(before, after, candidates) {
  if (!pointerMatches(after, candidates)) {
    return false;
  }
  if (before === null) {
    return true;
  }
  return (
    before.x !== after.x || before.y !== after.y || pointerMatches(before, candidates)
  );
}

async function pollPointer(client, sessionId, candidates, observations) {
  const deadline = Date.now() + POINTER_SETTLE_MS;
  let last = null;
  while (Date.now() < deadline) {
    const state = await readPageState(client, sessionId);
    observations.presentStatus = state.presentStatus;
    if (state.lastPointer !== null) {
      last = state.lastPointer;
      observations.pointer.x = state.lastPointer.x;
      observations.pointer.y = state.lastPointer.y;
    }
    if (pointerMatches(state.lastPointer, candidates)) {
      return { matched: true, pointer: state.lastPointer };
    }
    await sleep(POLL_INTERVAL_MS);
  }
  return { matched: false, pointer: last };
}

async function dispatchTrustedPointer(client, sessionId, target) {
  return client.send(
    "Input.dispatchMouseEvent",
    {
      type: "mouseMoved",
      x: target.x,
      y: target.y,
      button: "none",
      buttons: 0,
      pointerType: "mouse",
    },
    sessionId,
  );
}

function dispatchSyntheticPointer(client, sessionId, target) {
  const expression = [
    "(() => {",
    `  const canvas = document.getElementById(${JSON.stringify(CANVAS_ID)});`,
    "  if (!canvas) { return false; }",
    "  canvas.dispatchEvent(new PointerEvent('pointermove', {",
    `    clientX: ${target.x}, clientY: ${target.y},`,
    "    bubbles: true, cancelable: true, pointerId: 1, pointerType: 'mouse',",
    "  }));",
    "  return true;",
    "})()",
  ].join("\n");
  return client.send("Runtime.evaluate", { expression, returnByValue: true }, sessionId);
}

async function drivePointer(client, sessionId, observations) {
  const geometry = await readCanvasGeometry(client, sessionId);
  if (geometry === null) {
    observations.pointer.note = `the page carries no #${CANVAS_ID} element to move the pointer over`;
    return;
  }
  const target = pointerTarget(geometry);
  if (target === null) {
    observations.pointer.note =
      "the canvas has no visible region inside the browser viewport";
    return;
  }
  const candidates = pointerCandidates(geometry, target);
  try {
    const before = (await readPageState(client, sessionId)).lastPointer;
    await dispatchTrustedPointer(client, sessionId, target);
    const observed = await pollPointer(client, sessionId, candidates, observations);
    if (observed.matched && pointerSettled(before, observed.pointer, candidates)) {
      observations.pointer.mode = INPUT_MODE_TRUSTED;
      observations.pointer.observed = true;
      return;
    }
    observations.pointer.note =
      "the trusted Input.dispatchMouseEvent did not move the published pointer";
  } catch (error) {
    observations.pointer.note = `the trusted pointer dispatch failed: ${error.message}`;
  }
  try {
    const before = (await readPageState(client, sessionId)).lastPointer;
    await dispatchSyntheticPointer(client, sessionId, target);
    const observed = await pollPointer(client, sessionId, candidates, observations);
    if (observed.matched && pointerSettled(before, observed.pointer, candidates)) {
      observations.pointer.mode = INPUT_MODE_UNTRUSTED;
      observations.pointer.observed = true;
      return;
    }
    observations.pointer.note += " the untrusted fallback did not move the published pointer";
  } catch (error) {
    observations.pointer.note += ` the untrusted fallback failed: ${error.message}`;
  }
}

const EMPTY_INPUT_STATE = {
  present: false,
  booted: false,
  frameCount: 0,
  prefsLoaded: false,
  prefsLoadFailureReason: null,
  mouseButtons: [null, null, null],
  hasSetPreference: false,
  hasGetPreference: false,
};

async function readInputState(client, sessionId) {
  const evaluation = await client.send(
    "Runtime.evaluate",
    { expression: INPUT_STATE_EXPRESSION, returnByValue: true },
    sessionId,
  );
  const raw = evaluation?.result?.value;
  if (typeof raw !== "string") {
    return { ...EMPTY_INPUT_STATE };
  }
  try {
    const parsed = JSON.parse(raw);
    const buttons = Array.isArray(parsed.mouseButtons) ? parsed.mouseButtons : [];
    const read = (index) => {
      const value = buttons[index];
      return typeof value === "number" && Number.isFinite(value) ? value : null;
    };
    return {
      present: parsed.present === true,
      booted: parsed.booted === true,
      frameCount: Number(parsed.frameCount) || 0,
      prefsLoaded: parsed.prefsLoaded === true,
      prefsLoadFailureReason:
        typeof parsed.prefsLoadFailureReason === "number" ? parsed.prefsLoadFailureReason : null,
      mouseButtons: [read(0), read(1), read(2)],
      hasSetPreference: parsed.hasSetPreference === true,
      hasGetPreference: parsed.hasGetPreference === true,
    };
  } catch {
    return { ...EMPTY_INPUT_STATE };
  }
}

// The engine drains a queued mouse button on the next frame tick, so the
// driver polls the published state until the transition shows up.
async function waitForMouseButton(client, sessionId, index, wantDown) {
  const deadline = Date.now() + INPUT_SETTLE_MS;
  let value = null;
  while (Date.now() < deadline) {
    const state = await readInputState(client, sessionId);
    value = state.mouseButtons[index];
    if (value !== null) {
      const held = (value & MOUSE_STATE_DOWN) !== 0;
      const settled = (value & MOUSE_STATE_PRESSED) === 0;
      if (wantDown ? held && settled : value === 0) {
        return value;
      }
    }
    await sleep(POLL_INTERVAL_MS);
  }
  return value;
}

function dispatchTrustedMouseButton(client, sessionId, target, spec, type) {
  return client.send(
    "Input.dispatchMouseEvent",
    {
      type,
      x: target.x,
      y: target.y,
      button: spec.button,
      buttons: type === "mousePressed" ? spec.buttons : 0,
      clickCount: 1,
      pointerType: "mouse",
    },
    sessionId,
  );
}

function dispatchSyntheticMouseButton(client, sessionId, target, spec, type) {
  const pressed = type === "pointerdown";
  const expression = [
    "(() => {",
    "  if (typeof window.PointerEvent !== 'function') { return false; }",
    `  window.dispatchEvent(new PointerEvent(${JSON.stringify(type)}, {`,
    `    button: ${spec.index}, buttons: ${pressed ? spec.buttons : 0},`,
    `    clientX: ${target.x}, clientY: ${target.y},`,
    "    bubbles: true, cancelable: true, pointerId: 1, pointerType: 'mouse',",
    "  }));",
    "  return true;",
    "})()",
  ].join("\n");
  return client.send("Runtime.evaluate", { expression, returnByValue: true }, sessionId);
}

async function driveOneMouseButton(client, sessionId, target, spec) {
  const result = {
    button: spec.button,
    index: spec.index,
    press_state: null,
    release_state: null,
    pressed: false,
    released: false,
    mode: INPUT_MODE_NONE,
    note: "",
  };
  let trusted = false;
  try {
    await dispatchTrustedMouseButton(client, sessionId, target, spec, "mousePressed");
    result.press_state = await waitForMouseButton(client, sessionId, spec.index, true);
    result.pressed = result.press_state !== null && result.press_state !== 0;
    await dispatchTrustedMouseButton(client, sessionId, target, spec, "mouseReleased");
    result.release_state = await waitForMouseButton(client, sessionId, spec.index, false);
    result.released = result.release_state === 0;
    trusted = result.pressed && result.released;
    if (!trusted) {
      result.note =
        "the trusted Input.dispatchMouseEvent did not drive the engine's mouse button state";
    }
  } catch (error) {
    result.note = `the trusted mouse dispatch failed: ${error.message}`;
  }
  if (trusted) {
    result.mode = INPUT_MODE_TRUSTED;
    return result;
  }
  try {
    await dispatchSyntheticMouseButton(client, sessionId, target, spec, "pointerdown");
    result.press_state = await waitForMouseButton(client, sessionId, spec.index, true);
    result.pressed = result.press_state !== null && result.press_state !== 0;
    await dispatchSyntheticMouseButton(client, sessionId, target, spec, "pointerup");
    result.release_state = await waitForMouseButton(client, sessionId, spec.index, false);
    result.released = result.release_state === 0;
    if (result.pressed && result.released) {
      result.mode = INPUT_MODE_UNTRUSTED;
    } else {
      result.note += " the untrusted fallback did not drive the engine's mouse button state";
    }
  } catch (error) {
    result.note += ` the untrusted fallback failed: ${error.message}`;
  }
  return result;
}

async function driveMouseButtons(client, sessionId, observations) {
  let target = null;
  try {
    const geometry = await readCanvasGeometry(client, sessionId);
    target = geometry === null ? null : pointerTarget(geometry);
  } catch {
    target = null;
  }
  const results = [];
  for (const spec of MOUSE_BUTTONS) {
    if (target === null) {
      results.push({
        button: spec.button,
        index: spec.index,
        press_state: null,
        release_state: null,
        pressed: false,
        released: false,
        mode: INPUT_MODE_NONE,
        note: "the page carries no visible canvas to press the mouse button on",
      });
      continue;
    }
    try {
      results.push(await driveOneMouseButton(client, sessionId, target, spec));
    } catch (error) {
      results.push({
        button: spec.button,
        index: spec.index,
        press_state: null,
        release_state: null,
        pressed: false,
        released: false,
        mode: INPUT_MODE_NONE,
        note: `the mouse button probe failed: ${error.message}`,
      });
    }
  }
  observations.mouseButtons = results;
}

function preferenceWriteExpression(key, value) {
  return [
    "(() => {",
    "  const state = window.__unitas;",
    "  if (!state || typeof state.setPreference !== 'function') {",
    "    return JSON.stringify({ present: false });",
    "  }",
    "  try {",
    `    const status = state.setPreference(${JSON.stringify(key)}, ${JSON.stringify(value)});`,
    "    return JSON.stringify({",
    "      present: true,",
    "      status: typeof status === 'number' && Number.isFinite(status) ? status : null,",
    "    });",
    "  } catch (error) {",
    "    return JSON.stringify({ present: false, error: String(error) });",
    "  }",
    "})()",
  ].join("\n");
}

function preferenceReadExpression(key) {
  return [
    "(() => {",
    "  const state = window.__unitas;",
    "  if (!state || typeof state.getPreference !== 'function') {",
    "    return JSON.stringify({ present: false });",
    "  }",
    "  try {",
    `    const value = state.getPreference(${JSON.stringify(key)});`,
    "    return JSON.stringify({",
    "      present: true,",
    "      value: typeof value === 'string' ? value : null,",
    "    });",
    "  } catch (error) {",
    "    return JSON.stringify({ present: false, error: String(error) });",
    "  }",
    "})()",
  ].join("\n");
}

async function evaluateJsonExpression(client, sessionId, expression, awaitPromise = false) {
  const evaluation = await client.send(
    "Runtime.evaluate",
    { expression, returnByValue: true, awaitPromise },
    sessionId,
  );
  const raw = evaluation?.result?.value;
  if (typeof raw !== "string") {
    return null;
  }
  try {
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? parsed : null;
  } catch {
    return null;
  }
}

async function readMainLoaderId(client, sessionId) {
  const tree = await client.send("Page.getFrameTree", {}, sessionId);
  const loaderId = tree?.frameTree?.frame?.loaderId;
  return typeof loaderId === "string" ? loaderId : "";
}

async function waitForBoot(client, sessionId, timeoutMs) {
  const deadline = Date.now() + timeoutMs;
  let state = null;
  while (Date.now() < deadline) {
    try {
      state = await readPageState(client, sessionId);
      if (state.booted && state.frameCount > 0) {
        return state;
      }
    } catch {
      // The previous execution context died with the navigation; try again.
    }
    await sleep(POLL_INTERVAL_MS);
  }
  return state;
}

// Reloads the page and waits for the new document to boot. The loader id
// tells the old document apart from the new one.
async function reloadPage(client, sessionId, options) {
  const before = await readMainLoaderId(client, sessionId);
  await client.send("Page.navigate", { url: options.url }, sessionId);
  const deadline = Date.now() + NAVIGATION_TIMEOUT_MS;
  let loaderId = before;
  while (Date.now() < deadline) {
    try {
      loaderId = await readMainLoaderId(client, sessionId);
    } catch {
      loaderId = "";
    }
    if (loaderId !== "" && loaderId !== before) {
      break;
    }
    await sleep(POLL_INTERVAL_MS);
  }
  if (loaderId === "" || loaderId === before) {
    return false;
  }
  const state = await waitForBoot(client, sessionId, NAVIGATION_TIMEOUT_MS);
  return state !== null && state.booted && state.frameCount > 0;
}

async function drivePreferences(client, sessionId, options, observations) {
  const prefs = observations.prefs;
  prefs.key = PREFS_PROBE_KEY;
  prefs.value = PREFS_PROBE_VALUE;
  const support = await readInputState(client, sessionId);
  if (!support.hasSetPreference || !support.hasGetPreference) {
    prefs.note =
      "the page publishes no setPreference/getPreference on window.__unitas; " +
      "the persistence probe was not run";
    return;
  }
  if (!support.booted) {
    prefs.note = "the page published no booted state; the persistence probe was not run";
    return;
  }
  const write = await evaluateJsonExpression(
    client,
    sessionId,
    preferenceWriteExpression(PREFS_PROBE_KEY, PREFS_PROBE_VALUE),
  );
  if (write === null || write.present !== true || typeof write.status !== "number") {
    const reason = typeof write?.error === "string" ? `: ${write.error}` : "";
    prefs.note = `the page refused the preference write${reason}`;
    return;
  }
  prefs.write_status = write.status;
  const reloaded = await reloadPage(client, sessionId, options);
  prefs.reloaded = reloaded;
  if (!reloaded) {
    prefs.note = "the page did not boot a new document after the reload";
    return;
  }
  const read = await evaluateJsonExpression(
    client,
    sessionId,
    preferenceReadExpression(PREFS_PROBE_KEY),
  );
  if (read === null || read.present !== true || typeof read.value !== "string") {
    prefs.read_after_reload = "";
    prefs.note = "the reloaded page published no readable preference";
  } else {
    prefs.read_after_reload = read.value;
    prefs.stable = read.value === prefs.value;
  }
  const after = await readInputState(client, sessionId);
  prefs.prefs_loaded = after.prefsLoaded;
}

async function readPreferenceValue(client, sessionId, key) {
  const read = await evaluateJsonExpression(client, sessionId, preferenceReadExpression(key));
  if (read === null || read.present !== true || typeof read.value !== "string") {
    return null;
  }
  return read.value;
}

async function writePreferenceValue(client, sessionId, key, value) {
  const write = await evaluateJsonExpression(
    client,
    sessionId,
    preferenceWriteExpression(key, value),
  );
  if (write === null || write.present !== true || typeof write.status !== "number") {
    return null;
  }
  return write.status;
}

async function readServedIdentity(client, sessionId) {
  const result = await evaluateJsonExpression(
    client,
    sessionId,
    IDENTITY_FILE_EXPRESSION,
    true,
  );
  if (result === null || result.present !== true) {
    return null;
  }
  return {
    company: typeof result.company === "string" ? result.company : "",
    product: typeof result.product === "string" ? result.product : "",
  };
}

async function switchServedIdentity(client, sessionId, company, product) {
  const result = await evaluateJsonExpression(
    client,
    sessionId,
    laneIdentityExpression(company, product),
    true,
  );
  if (result === null || result.present !== true) {
    return null;
  }
  return {
    company: typeof result.company === "string" ? result.company : "",
    product: typeof result.product === "string" ? result.product : "",
  };
}

async function driveIdentityIsolation(client, sessionId, options, observations) {
  const isolation = observations.prefsIsolation;
  const original = await readServedIdentity(client, sessionId);
  if (original === null) {
    isolation.note =
      "the page could not read the served unity_identity.txt from the package root";
    return;
  }
  isolation.originalIdentity = original;
  const writeStatus = await writePreferenceValue(
    client,
    sessionId,
    PREFS_PROBE_KEY,
    PREFS_PROBE_VALUE,
  );
  if (writeStatus === null) {
    isolation.note = "the page refused the preference write for the served identity";
    return;
  }
  isolation.writeStatus = writeStatus;
  const originalValue = await readPreferenceValue(client, sessionId, PREFS_PROBE_KEY);
  isolation.originalValue = originalValue === null ? "" : originalValue;
  if (!(await reloadPage(client, sessionId, options))) {
    isolation.note = "the page did not boot a new document after the first identity's write";
    return;
  }
  const survived = await readPreferenceValue(client, sessionId, PREFS_PROBE_KEY);
  isolation.originalSurvivedReload =
    survived !== null && survived === isolation.originalValue && isolation.originalValue !== "";
  const other = await switchServedIdentity(
    client,
    sessionId,
    `${original.company || "unity"}${OTHER_IDENTITY_SUFFIX}`,
    `${original.product || "player"}${OTHER_IDENTITY_SUFFIX}`,
  );
  if (other === null) {
    isolation.note = "the lane control endpoint did not switch the served identity";
    return;
  }
  isolation.otherIdentity = other;
  if (!(await reloadPage(client, sessionId, options))) {
    isolation.note = "the page did not boot a new document after the identity switch";
    return;
  }
  const crossValue = await readPreferenceValue(client, sessionId, PREFS_PROBE_KEY);
  isolation.crossRead = crossValue !== null && crossValue !== "";
  const otherStatus = await writePreferenceValue(
    client,
    sessionId,
    PREFS_PROBE_KEY,
    OTHER_PROBE_VALUE,
  );
  if (otherStatus === null) {
    isolation.note = "the page refused the preference write for the second identity";
    return;
  }
  if (!(await reloadPage(client, sessionId, options))) {
    isolation.note = "the page did not boot a new document after the second identity's write";
    return;
  }
  const otherValue = await readPreferenceValue(client, sessionId, PREFS_PROBE_KEY);
  isolation.otherValue = otherValue === null ? "" : otherValue;
  const restored = await switchServedIdentity(client, sessionId, null, null);
  if (restored === null) {
    isolation.note = "the lane control endpoint did not restore the identity on disk";
    return;
  }
  if (!(await reloadPage(client, sessionId, options))) {
    isolation.note = "the page did not boot a new document after the identity restore";
    return;
  }
  const restoredValue = await readPreferenceValue(client, sessionId, PREFS_PROBE_KEY);
  isolation.originalIntact =
    restoredValue !== null &&
    restoredValue === isolation.originalValue &&
    isolation.originalValue !== "";
}

async function driveBlockedStorage(client, sessionId, options, observations) {
  const failure = observations.prefsStorageFailure;
  let identifier = "";
  try {
    const installed = await client.send(
      "Page.addScriptToEvaluateOnNewDocument",
      { source: BLOCKED_STORAGE_SCRIPT },
      sessionId,
    );
    identifier = typeof installed?.identifier === "string" ? installed.identifier : "";
    failure.installed = true;
  } catch (error) {
    failure.note = `the browser refused the CDP storage override: ${error.message}`;
    return;
  }
  try {
    if (!(await reloadPage(client, sessionId, options))) {
      failure.note = "the page did not boot a new document with the shadowed storage";
      return;
    }
    const state = await readInputState(client, sessionId);
    const published = state.prefsLoadFailureReason;
    failure.observed =
      state.prefsLoaded === false && published === PREFS_FAILURE_PERMISSION_DENIED;
    if (failure.observed) {
      failure.reason = published;
    } else {
      failure.reason = PREFS_FAILURE_PERMISSION_DENIED;
      failure.note =
        "the shadowed browser storage did not produce a storage failure " +
        `(prefsLoaded=${state.prefsLoaded}, prefsLoadFailureReason=${published})`;
    }
  } finally {
    if (identifier !== "") {
      try {
        await client.send(
          "Page.removeScriptToEvaluateOnNewDocument",
          { identifier },
          sessionId,
        );
        failure.overrideRemoved = true;
      } catch (error) {
        const note = `the storage override could not be removed: ${error.message}`;
        failure.note = failure.note === "" ? note : `${failure.note}; ${note}`;
      }
    }
  }
}

async function installAudioOracle(client, sessionId, observations) {
  try {
    await client.send(
      "Page.addScriptToEvaluateOnNewDocument",
      { source: AUDIO_TAP_SCRIPT },
      sessionId,
    );
    observations.audio.oracle_installed = true;
  } catch (error) {
    observations.audio.note = `the audio oracle could not be installed: ${error.message}`;
  }
}

async function readPageNow(client, sessionId) {
  const evaluation = await client.send(
    "Runtime.evaluate",
    { expression: "performance.now()", returnByValue: true },
    sessionId,
  );
  const value = evaluation?.result?.value;
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

// The autoplay policy holds the context suspended until the page sees a real
// user gesture, so the lane dispatches a trusted one before it observes.
async function dispatchTrustedGesture(client, sessionId) {
  try {
    await client.send("Emulation.setFocusEmulationEnabled", { enabled: true }, sessionId);
  } catch {
    // The gesture still reaches the page without the focus emulation.
  }
  const geometry = await readCanvasGeometry(client, sessionId);
  const target = geometry === null ? null : pointerTarget(geometry);
  if (target !== null) {
    try {
      await client.send(
        "Input.dispatchMouseEvent",
        {
          type: "mousePressed",
          x: target.x,
          y: target.y,
          button: "left",
          buttons: 1,
          clickCount: 1,
          pointerType: "mouse",
        },
        sessionId,
      );
      await client.send(
        "Input.dispatchMouseEvent",
        {
          type: "mouseReleased",
          x: target.x,
          y: target.y,
          button: "left",
          buttons: 0,
          clickCount: 1,
          pointerType: "mouse",
        },
        sessionId,
      );
      return { mode: INPUT_MODE_TRUSTED, note: "" };
    } catch (error) {
      try {
        await dispatchTrustedSpace(client, sessionId, "keyDown");
        await sleep(50);
        await dispatchTrustedSpace(client, sessionId, "keyUp");
        return {
          mode: INPUT_MODE_TRUSTED,
          note: `the trusted pointer gesture failed (${error.message}); a trusted key was used`,
        };
      } catch (keyError) {
        return {
          mode: INPUT_MODE_NONE,
          note: `no trusted gesture could be dispatched: ${keyError.message}`,
        };
      }
    }
  }
  try {
    await dispatchTrustedSpace(client, sessionId, "keyDown");
    await sleep(50);
    await dispatchTrustedSpace(client, sessionId, "keyUp");
    return {
      mode: INPUT_MODE_TRUSTED,
      note: "the page carries no visible canvas, so a trusted key was used",
    };
  } catch (error) {
    return {
      mode: INPUT_MODE_NONE,
      note: `no trusted gesture could be dispatched: ${error.message}`,
    };
  }
}

async function readAudioTap(client, sessionId, start, end) {
  const expression = [
    "(() => {",
    "  const tap = window.__unitasAudioTap;",
    "  if (!tap) {",
    "    return JSON.stringify({ present: false });",
    "  }",
    `  const start = ${JSON.stringify(start)};`,
    `  const end = ${JSON.stringify(end)};`,
    "  const ticks = tap.ticks.filter((tick) => tick.t >= start && tick.t <= end);",
    "  return JSON.stringify({",
    "    present: true,",
    "    installed: tap.installed === true,",
    "    constructor_found: tap.constructorFound === true,",
    "    contexts: tap.contexts,",
    "    sample_rate: tap.sampleRate,",
    "    state: tap.state,",
    "    errors: tap.errors,",
    "    total_ticks: tap.ticks.length,",
    "    ticks: ticks,",
    "  });",
    "})()",
  ].join("\n");
  const evaluation = await client.send(
    "Runtime.evaluate",
    { expression, returnByValue: true },
    sessionId,
  );
  const raw = evaluation?.result?.value;
  if (typeof raw !== "string") {
    return null;
  }
  try {
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? parsed : null;
  } catch {
    return null;
  }
}

// Observes the engine's mixed output for a fixed window after a real gesture.
// The context state is recorded as a diagnostic; only the measured energy
// decides the lane.
async function observeAudio(client, sessionId, observations) {
  const audio = observations.audio;
  const gesture = await dispatchTrustedGesture(client, sessionId);
  audio.gesture = gesture.mode;
  audio.gesture_note = gesture.note;
  const gestureAt = await readPageNow(client, sessionId);
  audio.window_start = gestureAt + AUDIO_SETTLE_MS;
  audio.window_end = audio.window_start + AUDIO_OBSERVE_MS;
  await sleep(AUDIO_SETTLE_MS + AUDIO_OBSERVE_MS);
  const tap = await readAudioTap(client, sessionId, audio.window_start, audio.window_end);
  if (tap === null) {
    audio.note = "the page published no audio oracle; the tap never installed";
    return;
  }
  audio.present = tap.present === true;
  audio.installed = tap.installed === true;
  audio.constructor_found = tap.constructor_found === true;
  audio.contexts = Number(tap.contexts) || 0;
  audio.sample_rate = Number(tap.sample_rate) || 0;
  audio.state = typeof tap.state === "string" ? tap.state : "none";
  audio.errors = Array.isArray(tap.errors) ? tap.errors.map((entry) => String(entry)) : [];
  audio.total_ticks = Number(tap.total_ticks) || 0;
  audio.ticks = Array.isArray(tap.ticks) ? tap.ticks : [];
}

async function readCanvasGeometry(client, sessionId) {
  const expression = [
    "(() => {",
    `  const canvas = document.getElementById(${JSON.stringify(CANVAS_ID)});`,
    "  if (!canvas) { return null; }",
    "  canvas.scrollIntoView({ block: 'center', inline: 'center' });",
    "  const rect = canvas.getBoundingClientRect();",
    "  return JSON.stringify({",
    "    rect: { x: rect.x + window.scrollX, y: rect.y + window.scrollY, width: rect.width, height: rect.height },",
    "    viewport: { x: rect.x, y: rect.y, width: rect.width, height: rect.height },",
    "    scrollX: window.scrollX,",
    "    scrollY: window.scrollY,",
    "    viewportWidth: window.innerWidth,",
    "    viewportHeight: window.innerHeight,",
    "    backingWidth: canvas.width,",
    "    backingHeight: canvas.height,",
    "  });",
    "})()",
  ].join("\n");
  const evaluation = await client.send(
    "Runtime.evaluate",
    { expression, returnByValue: true },
    sessionId,
  );
  const raw = evaluation?.result?.value;
  if (typeof raw !== "string") {
    return null;
  }
  try {
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? parsed : null;
  } catch {
    return null;
  }
}

function killChrome(chromeProcess) {
  if (chromeProcess.exitCode !== null || chromeProcess.signalCode !== null) {
    return;
  }
  try {
    process.kill(-chromeProcess.pid, "SIGKILL");
  } catch {
    chromeProcess.kill("SIGKILL");
    return;
  }
  try {
    chromeProcess.kill("SIGKILL");
  } catch {
    return;
  }
}

async function stopChrome(chromeProcess) {
  if (chromeProcess.exitCode !== null) {
    return;
  }
  const exited = new Promise((resolve) => {
    chromeProcess.once("exit", resolve);
  });
  killChrome(chromeProcess);
  await Promise.race([exited, sleep(CHROME_STOP_TIMEOUT_MS)]);
}

function writeConsoleLog(path, consoleMessages, exceptions, chromeOutput) {
  if (!path) {
    return;
  }
  const lines = [];
  for (const message of consoleMessages) {
    lines.push(`[${message.type}] ${message.text}`);
  }
  for (const exception of exceptions) {
    lines.push(`[exception] ${exception}`);
  }
  for (const chunk of chromeOutput) {
    lines.push(`[chrome] ${chunk.trimEnd()}`);
  }
  writeFileSync(path, `${lines.join("\n")}\n`);
}

async function drivePage(options, client, sessionId, observations) {
  const deadline = Date.now() + options.timeoutSeconds * 1000;
  let state = { ...EMPTY_STATE };
  while (Date.now() < deadline) {
    state = await readPageState(client, sessionId);
    if (state.frameCount > 0 && observations.firstFrameCount === null) {
      observations.firstFrameCount = state.frameCount;
      observations.firstFrameNow = state.now;
    }
    if (state.error !== null) {
      observations.reason = `the web player reported an error: ${state.error}`;
      break;
    }
    if (state.booted && state.frameCount >= options.minFrames) {
      break;
    }
    await sleep(POLL_INTERVAL_MS);
  }
  observations.frameCount = state.frameCount;
  observations.booted = state.booted;
  observations.error = state.error;
  observations.presentStatus = state.presentStatus;
  if (observations.reason === "" && observations.firstFrameCount === null) {
    observations.reason =
      `the page exposed no advancing frame counter within ${options.timeoutSeconds}s`;
    return;
  }
  if (observations.reason !== "") {
    return;
  }
  if (!state.booted) {
    observations.reason = `the web player never reported a boot within ${options.timeoutSeconds}s`;
    return;
  }
  if (state.frameCount < options.minFrames) {
    observations.reason =
      `the web player advanced ${state.frameCount} frames; ` +
      `at least ${options.minFrames} are required`;
    return;
  }
  const finalNow = state.now > 0 ? state.now : Date.now();
  const startedNow = observations.firstFrameNow > 0 ? observations.firstFrameNow : finalNow;
  observations.elapsedSeconds = Math.max((finalNow - startedNow) / 1000, 0);
  const advanced = state.frameCount - observations.firstFrameCount;
  observations.framesPerSecond =
    observations.elapsedSeconds > 0 ? advanced / observations.elapsedSeconds : 0;
}

async function captureScreenshot(client, sessionId, path, observations) {
  try {
    const geometry = await readCanvasGeometry(client, sessionId);
    observations.canvasRect = geometry === null ? null : geometry.rect;
    if (geometry === null) {
      observations.screenshotError = `the page carries no #${CANVAS_ID} element`;
      return;
    }
    if (geometry.rect.width <= 0 || geometry.rect.height <= 0) {
      observations.screenshotError =
        "the canvas has no visible region; the pixel oracle refuses a full-page screenshot";
      return;
    }
    const parameters = {
      format: "png",
      clip: { ...geometry.rect, scale: 1 },
      captureBeyondViewport: true,
    };
    const capture = await client.send("Page.captureScreenshot", parameters, sessionId);
    const data = capture?.data ?? "";
    if (!data) {
      observations.screenshotError = "the browser captured no screenshot data";
      return;
    }
    writeFileSync(path, Buffer.from(data, "base64"));
    observations.screenshot = path;
  } catch (error) {
    observations.screenshotError = `the browser refused the screenshot: ${error.message}`;
  }
}

function createObservations() {
  return {
    reason: "",
    frameCount: 0,
    booted: false,
    error: null,
    firstFrameCount: null,
    firstFrameNow: 0,
    elapsedSeconds: 0,
    framesPerSecond: 0,
    screenshot: "",
    screenshotError: "",
    canvasRect: null,
    presentStatus: null,
    pointer: { mode: INPUT_MODE_NONE, observed: false, x: null, y: null, note: "" },
    input: { mode: INPUT_MODE_NONE, before: null, down: null, up: null, note: "" },
    bodyMotionFramesBefore: null,
    bodyMotionFramesAfter: null,
    dashMarkerSeen: false,
    gamepad: {
      fixture_installed: false,
      connected: null,
      button_observed: false,
      axis_observed: false,
      buttons: [],
      axes: [],
      note: "",
    },
    deviceProbeRan: false,
    focus: {
      before: null,
      blurred: null,
      after: null,
      focus_delivered_count: null,
      focus_delivered_count_before: null,
      pause_delivered_count: null,
      pause_delivered_count_before: null,
      note: "",
    },
    mouseButtons: [],
    prefs: {
      key: PREFS_PROBE_KEY,
      value: PREFS_PROBE_VALUE,
      write_status: PREFERENCE_WRITE_UNOBSERVED,
      reloaded: false,
      read_after_reload: "",
      stable: false,
      prefs_loaded: false,
      note: "",
    },
    prefsIsolation: {
      originalIdentity: null,
      otherIdentity: null,
      writeStatus: PREFERENCE_WRITE_UNOBSERVED,
      originalValue: "",
      otherValue: "",
      originalSurvivedReload: false,
      crossRead: false,
      originalIntact: false,
      note: "",
    },
    prefsStorageFailure: {
      reason: PREFS_FAILURE_PERMISSION_DENIED,
      observed: false,
      installed: false,
      overrideRemoved: false,
      consoleErrorCount: 0,
      exceptionCount: 0,
      note: "",
    },
    profilerFirst: null,
    profilerSecond: null,
    audio: {
      present: false,
      oracle_installed: false,
      installed: false,
      constructor_found: false,
      contexts: 0,
      sample_rate: 0,
      state: "none",
      errors: [],
      total_ticks: 0,
      ticks: [],
      window_start: 0,
      window_end: 0,
      gesture: INPUT_MODE_NONE,
      gesture_note: "",
      note: "",
    },
  };
}

async function runDriver(options) {
  const started = Date.now();
  const chrome = resolveChrome(options.chrome);
  const observations = createObservations();
  const session = {
    chromeProcess: null,
    client: null,
    sessionId: "",
    consoleMessages: [],
    consoleErrors: [],
    exceptions: [],
    chromeOutput: [],
  };
  if (chrome.path === "") {
    observations.reason = chrome.reason;
    return {
      observations,
      consoleMessages: session.consoleMessages,
      consoleErrors: session.consoleErrors,
      exceptions: session.exceptions,
      chromeOutput: session.chromeOutput,
      chrome: chrome.path,
    };
  }
  const userDataDir = mkdtempSync(join(tmpdir(), "unitas-web-lane-"));
  try {
    await launchBrowserSession(session, chrome, userDataDir, observations);
    await session.client.send("Page.navigate", { url: options.url }, session.sessionId);
    await drivePage(options, session.client, session.sessionId, observations);
    await collectDeviceObservations(session, observations);
    await captureScreenshot(session.client, session.sessionId, options.screenshot, observations);
    recordFailureReason(observations, session.consoleErrors, session.exceptions);
    await runLateProbes(session, options, observations);
  } catch (error) {
    observations.reason = `the browser driver failed: ${error.message}`;
  } finally {
    if (session.client !== null) {
      session.client.close();
    }
    if (session.chromeProcess !== null) {
      await stopChrome(session.chromeProcess);
    }
    rmSync(userDataDir, { recursive: true, force: true });
  }
  return {
    observations,
    consoleMessages: session.consoleMessages,
    consoleErrors: session.consoleErrors,
    exceptions: session.exceptions,
    chromeOutput: session.chromeOutput,
    chrome: chrome.path,
    durationSeconds: (Date.now() - started) / 1000,
  };
}

async function launchBrowserSession(session, chrome, userDataDir, observations) {
  session.chromeProcess = spawn(chrome.path, chromeArguments(userDataDir), {
    detached: true,
    stdio: ["ignore", "pipe", "pipe"],
  });
  session.chromeProcess.stdout.on("data", (chunk) => {
    session.chromeOutput.push(String(chunk));
  });
  session.chromeProcess.stderr.on("data", (chunk) => {
    session.chromeOutput.push(String(chunk));
  });
  const endpoint = await readEndpoint(session.chromeProcess, userDataDir);
  session.client = new DevtoolsClient(endpoint);
  await session.client.connect();
  const target = await session.client.send("Target.createTarget", { url: "about:blank" });
  const attached = await session.client.send("Target.attachToTarget", {
    targetId: target.targetId,
    flatten: true,
  });
  const sessionId = String(attached.sessionId);
  session.sessionId = sessionId;
  session.client.on((message) => {
    collectPageEvents(
      message,
      sessionId,
      session.consoleMessages,
      session.consoleErrors,
      session.exceptions,
    );
  });
  await session.client.send("Runtime.enable", {}, sessionId);
  await session.client.send("Page.enable", {}, sessionId);
  await installAudioOracle(session.client, sessionId, observations);
  await installGamepadFixture(session.client, sessionId, observations);
}

async function collectDeviceObservations(session, observations) {
  if (observations.reason !== "") {
    return;
  }
  await observeAudio(session.client, session.sessionId, observations);
  await driveInput(session.client, session.sessionId, observations);
  await driveGameplayInput(session.client, session.sessionId, observations, session.consoleMessages);
  await sampleProfiler(session.client, session.sessionId, observations);
  await drivePointer(session.client, session.sessionId, observations);
  observations.deviceProbeRan = true;
  await driveGamepad(session.client, session.sessionId, observations, session.consoleMessages);
  await driveFocus(session.client, session.sessionId, observations, session.consoleMessages);
}

function recordFailureReason(observations, consoleErrors, exceptions) {
  if (observations.reason === "" && observations.screenshotError !== "") {
    observations.reason = observations.screenshotError;
  }
  if (observations.reason === "" && observations.canvasRect === null) {
    observations.reason = `the page carries no #${CANVAS_ID} element`;
  }
  if (observations.reason === "" && consoleErrors.length > 0) {
    observations.reason =
      `the browser console reported ${consoleErrors.length} error(s): ` +
      consoleErrors.map((entry) => entry.text).join(" | ");
  }
  if (observations.reason === "" && exceptions.length > 0) {
    observations.reason =
      `the page raised ${exceptions.length} uncaught exception(s): ` +
      exceptions.join(" | ");
  }
}

async function runLateProbes(session, options, observations) {
  // The new facts are collected after the screenshot, so the screenshot still
  // belongs to the first session. They never set observations.reason.
  try {
    await driveMouseButtons(session.client, session.sessionId, observations);
  } catch (error) {
    observations.mouseButtons = MOUSE_BUTTONS.map((spec) => ({
      button: spec.button,
      index: spec.index,
      press_state: null,
      release_state: null,
      pressed: false,
      released: false,
      mode: INPUT_MODE_NONE,
      note: `the mouse button probe failed: ${error.message}`,
    }));
  }
  try {
    await drivePreferences(session.client, session.sessionId, options, observations);
  } catch (error) {
    const note = `the preference persistence probe failed: ${error.message}`;
    observations.prefs.note =
      observations.prefs.note === "" ? note : `${observations.prefs.note}; ${note}`;
  }
  try {
    await driveIdentityIsolation(session.client, session.sessionId, options, observations);
  } catch (error) {
    const note = `the identity isolation probe failed: ${error.message}`;
    observations.prefsIsolation.note =
      observations.prefsIsolation.note === "" ? note : `${observations.prefsIsolation.note}; ${note}`;
  }
  const consoleErrorSplit = session.consoleErrors.length;
  const exceptionSplit = session.exceptions.length;
  try {
    await driveBlockedStorage(session.client, session.sessionId, options, observations);
  } catch (error) {
    const note = `the blocked storage probe failed: ${error.message}`;
    observations.prefsStorageFailure.note =
      observations.prefsStorageFailure.note === ""
        ? note
        : `${observations.prefsStorageFailure.note}; ${note}`;
  }
  observations.prefsStorageFailure.consoleErrorCount =
    session.consoleErrors.length - consoleErrorSplit;
  observations.prefsStorageFailure.exceptionCount = session.exceptions.length - exceptionSplit;
}

function verdictOf(result, options) {
  const observations = result.observations;
  const blockedConsoleErrors = observations.prefsStorageFailure.consoleErrorCount;
  const blockedExceptions = observations.prefsStorageFailure.exceptionCount;
  const laneConsoleErrors = result.consoleErrors.slice(
    0,
    result.consoleErrors.length - blockedConsoleErrors,
  );
  const laneExceptions = result.exceptions.slice(0, result.exceptions.length - blockedExceptions);
  return {
    ok: observations.reason === "",
    reason: observations.reason,
    url: options.url,
    chrome: result.chrome,
    frame_count: observations.frameCount,
    min_frames: options.minFrames,
    first_frame_count: observations.firstFrameCount,
    elapsed_seconds: observations.elapsedSeconds,
    frames_per_second: observations.framesPerSecond,
    booted: observations.booted,
    error: observations.error,
    console_error_count: laneConsoleErrors.length,
    console_errors: laneConsoleErrors,
    exception_count: laneExceptions.length,
    exceptions: laneExceptions,
    blocked_storage_console_error_count: blockedConsoleErrors,
    console: result.consoleMessages,
    screenshot: observations.screenshot,
    screenshot_error: observations.screenshotError,
    canvas_rect: observations.canvasRect,
    present_status: observations.presentStatus,
    pointer_observed: observations.pointer.observed,
    pointer_mode: observations.pointer.mode,
    pointer_x: observations.pointer.x,
    pointer_y: observations.pointer.y,
    pointer_note: observations.pointer.note,
    input_mode: observations.input.mode,
    input_note: observations.input.note,
    key_state_before: observations.input.before,
    key_state_down: observations.input.down,
    key_state_up: observations.input.up,
    bodyMotionFramesBefore: observations.bodyMotionFramesBefore,
    bodyMotionFramesAfter: observations.bodyMotionFramesAfter,
    dashMarkerSeen: observations.dashMarkerSeen,
    gamepad_connected: observations.gamepad.connected === true,
    gamepad_button_observed: observations.gamepad.button_observed,
    gamepad_axis_observed: observations.gamepad.axis_observed,
    device_probe_ran: observations.deviceProbeRan,
    app_focus_before: observations.focus.before,
    app_focus_blurred: observations.focus.blurred,
    app_focus_after: observations.focus.after,
    focus_delivered_count: observations.focus.focus_delivered_count,
    focus_delivered_count_before: observations.focus.focus_delivered_count_before,
    pause_delivered_count: observations.focus.pause_delivered_count,
    pause_delivered_count_before: observations.focus.pause_delivered_count_before,
    mouse_buttons: observations.mouseButtons,
    prefs_persistence: observations.prefs,
    prefs_isolation: observations.prefsIsolation,
    prefs_storage_failure: observations.prefsStorageFailure,
    native_profiler_ms_first: observations.profilerFirst,
    native_profiler_ms_second: observations.profilerSecond,
    audio: observations.audio,
    console_log: options.consoleLog,
    // state.now is performance.now() inside the page, already ms since navigation start;
    // subtracting the Node-side driver start would mix time bases, so the value is emitted verbatim.
    first_frame_milliseconds:
      observations.firstFrameCount === null ? 0 : Math.max(observations.firstFrameNow, 0),
    driver_duration_seconds: result.durationSeconds ?? 0,
  };
}

async function main() {
  let options;
  try {
    options = parseArgs(process.argv.slice(2));
  } catch (error) {
    process.stdout.write(
      `${JSON.stringify({ ok: false, reason: error.message, frame_count: 0, console_error_count: 0 })}\n`,
    );
    process.exitCode = 2;
    return;
  }
  const result = await runDriver(options);
  writeConsoleLog(
    options.consoleLog,
    result.consoleMessages,
    result.exceptions,
    result.chromeOutput,
  );
  const verdict = verdictOf(result, options);
  process.stdout.write(`${JSON.stringify(verdict)}\n`);
  process.exitCode = verdict.ok ? 0 : 1;
}

await main();
