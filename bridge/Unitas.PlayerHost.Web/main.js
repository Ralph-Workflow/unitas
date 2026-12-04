import { dotnet } from './_framework/dotnet.js'

const MAX_DELTA_SECONDS = 0.1
const CANVAS_ID = 'unitas-canvas'
const SCRIPT_BLOCK_FRAMES = 512
const OUTPUT_CHANNELS = 2
const PREFS_IDENTITY_FILE = 'unity_identity.txt'
// The legacy unscoped key `unitas.playerprefs` is never read and never written, and its data is never imported.
const PREFS_STORAGE_KEY_PREFIX = 'unitas.playerprefs.v1.'
const PREFS_STORE_OK = 0
const PREFS_STORE_QUOTA_EXCEEDED = 1
const PREFS_STORE_PERMISSION_DENIED = 2
const PREFS_STORE_IO_ERROR = 3
// The keys the player drives the game with; the page must not scroll under them.
const GAME_KEYS = ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', ' ']
const GAME_KEY_CODES = ['Space']

function readSceneUrl() {
  const parameters = new URLSearchParams(window.location.search)
  return parameters.get('scene') || ''
}

async function resolveSceneUrl() {
  const parameter = readSceneUrl()
  if (parameter) {
    return parameter
  }
  const response = await fetch('scene.url')
  if (!response.ok) {
    throw new Error('the browser player could not read scene.url (HTTP ' + response.status + ')')
  }
  const sceneUrl = (await response.text()).trim()
  if (!sceneUrl) {
    throw new Error('scene.url is empty')
  }
  return sceneUrl
}

async function readScene(url) {
  const response = await fetch(url)
  if (!response.ok) {
    throw new Error('the browser player could not download the cooked scene ' + url + ' (HTTP ' + response.status + ')')
  }
  return new Uint8Array(await response.arrayBuffer())
}

async function fetchBytes(url) {
  const response = await fetch(url)
  if (!response.ok) {
    throw new Error('the browser player could not download ' + url + ' (HTTP ' + response.status + ')')
  }
  return new Uint8Array(await response.arrayBuffer())
}

function bytesToBase64(bytes) {
  let binary = ''
  const chunk = 0x8000
  for (let index = 0; index < bytes.length; index += chunk) {
    const slice = bytes.subarray(index, Math.min(index + chunk, bytes.length))
    binary += String.fromCharCode.apply(null, slice)
  }
  return btoa(binary)
}

async function fetchBytesBase64(url) {
  return bytesToBase64(await fetchBytes(url))
}

function resolveCanvas() {
  if (typeof document === 'undefined') {
    return null
  }
  return document.getElementById(CANVAS_ID)
}

function isGameKey(event) {
  if (GAME_KEYS.indexOf(event.key) !== -1) {
    return true
  }
  return GAME_KEY_CODES.indexOf(event.code) !== -1
}

function focusCanvas(canvas) {
  if (typeof canvas.focus !== 'function') {
    return
  }
  if (!canvas.hasAttribute('tabindex')) {
    canvas.tabIndex = -1
  }
  canvas.focus()
}

function attachInput(host) {
  if (typeof window.addEventListener !== 'function') {
    return
  }

  window.addEventListener('keydown', (event) => {
    if (isGameKey(event)) {
      event.preventDefault()
    }
    host.OnKey(event.keyCode, true)
  })
  window.addEventListener('keyup', (event) => host.OnKey(event.keyCode, false))
  window.addEventListener('pointerdown', (event) => host.OnMouseButton(event.button, true))
  window.addEventListener('pointerup', (event) => host.OnMouseButton(event.button, false))
  window.addEventListener('contextmenu', (event) => event.preventDefault())

  if (typeof document === 'undefined') {
    return
  }

  const canvas = document.getElementById(CANVAS_ID)
  if (canvas) {
    canvas.addEventListener('pointermove', (event) => host.OnPointerMove(event.clientX, event.clientY))
    canvas.addEventListener('pointerdown', () => focusCanvas(canvas))
  }
}

// The window, the document and the canvas all carry the focus state, so the host listens
// on all three; a page that dispatches the event on one of them must reach the host.
function attachWindowState(host) {
  if (typeof window.addEventListener !== 'function'
    || typeof host.SetFocus !== 'function'
    || typeof host.SetPaused !== 'function') {
    return
  }

  let focused = true
  let visible = typeof document === 'undefined' || document.visibilityState !== 'hidden'

  const apply = () => {
    const active = focused && visible
    host.SetFocus(active)
    host.SetPaused(!active)
  }

  const onFocus = () => {
    focused = true
    apply()
  }

  const onBlur = () => {
    focused = false
    apply()
  }

  window.addEventListener('focus', onFocus, true)
  window.addEventListener('blur', onBlur, true)

  if (typeof document === 'undefined' || typeof document.addEventListener !== 'function') {
    return
  }

  document.addEventListener('focus', onFocus, true)
  document.addEventListener('blur', onBlur, true)
  document.addEventListener('visibilitychange', () => {
    visible = document.visibilityState !== 'hidden'
    apply()
  })

  const canvas = document.getElementById(CANVAS_ID)
  if (canvas) {
    canvas.addEventListener('focus', onFocus, true)
    canvas.addEventListener('blur', onBlur, true)
  }
}

// The browser owns the gamepad: the page polls it once per frame and hands the host the
// changes only. A browser without the gamepad API simply has no gamepad.
function attachGamepad(host) {
  if (typeof navigator === 'undefined'
    || typeof navigator.getGamepads !== 'function'
    || typeof host.OnGamepadConnected !== 'function'
    || typeof host.OnGamepadButton !== 'function'
    || typeof host.OnGamepadAxis !== 'function') {
    return () => {}
  }

  const state = { connected: false, buttons: [], axes: [] }

  return () => {
    let pad = null
    try {
      const pads = navigator.getGamepads()
      for (let index = 0; index < pads.length; index += 1) {
        if (pads[index] && pads[index].connected) {
          pad = pads[index]
          break
        }
      }
    } catch (_error) {
      pad = null
    }

    if (!pad) {
      if (state.connected) {
        state.connected = false
        state.buttons = []
        state.axes = []
        host.OnGamepadConnected(false)
      }
      return
    }

    if (!state.connected) {
      state.connected = true
      host.OnGamepadConnected(true)
    }

    const buttons = pad.buttons || []
    for (let index = 0; index < buttons.length; index += 1) {
      const pressed = Boolean(buttons[index] && buttons[index].pressed)
      if (state.buttons[index] !== pressed) {
        state.buttons[index] = pressed
        host.OnGamepadButton(index, pressed)
      }
    }

    const axes = pad.axes || []
    for (let index = 0; index < axes.length; index += 1) {
      const value = Number(axes[index])
      if (!Number.isFinite(value)) {
        continue
      }
      if (state.axes[index] !== value) {
        state.axes[index] = value
        host.OnGamepadAxis(index, value)
      }
    }
  }
}

function installAutoSave(host) {
  const flush = () => {
    try {
      if (typeof host.SavePrefs === 'function') {
        host.SavePrefs()
      }
    } catch (_error) {
      // The engine reports a storage failure through its own surface.
    }
  }
  window.addEventListener('pagehide', flush)
  if (typeof document !== 'undefined' && typeof document.addEventListener === 'function') {
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'hidden') {
        flush()
      }
    })
  }
}

function escapeIdentityValue(value) {
  return String(value)
    .trim()
    .replace(/[^A-Za-z0-9_-]/gu, (character) => '%' + character.codePointAt(0).toString(16).toUpperCase().padStart(6, '0'))
}

function derivePrefsStorageKey(company, product) {
  return PREFS_STORAGE_KEY_PREFIX + escapeIdentityValue(company) + '.' + escapeIdentityValue(product)
}

function readIdentityField(line, name) {
  const prefix = name + '='
  if (!line || line.indexOf(prefix) !== 0) {
    return ''
  }
  return line.slice(prefix.length).trim()
}

function parseProjectIdentity(text) {
  const lines = String(text).split('\n')
  const company = readIdentityField(lines[0], 'company')
  const product = readIdentityField(lines[1], 'product')
  if (!company || !product) {
    return null
  }
  return { company, product }
}

async function readProjectIdentity() {
  let response
  try {
    response = await fetch(PREFS_IDENTITY_FILE)
  } catch (thrown) {
    throw new Error('the browser player could not fetch ' + PREFS_IDENTITY_FILE + ' (' + thrown.message + ')')
  }
  if (!response.ok) {
    throw new Error('the browser player could not read ' + PREFS_IDENTITY_FILE + ' (HTTP ' + response.status + ')')
  }
  const identity = parseProjectIdentity(await response.text())
  if (!identity) {
    throw new Error(PREFS_IDENTITY_FILE + ' does not carry both a company and a product')
  }
  return identity
}

function readPrefsStore(key) {
  let content
  try {
    content = window.localStorage.getItem(key)
  } catch (error) {
    return JSON.stringify(error && error.name === 'SecurityError' ? { state: 'denied' } : { state: 'io' })
  }
  if (content === null || content === undefined) {
    return JSON.stringify({ state: 'absent' })
  }
  return JSON.stringify({ state: 'ok', content: content })
}

function writePrefsStore(key, content) {
  try {
    window.localStorage.setItem(key, content)
    return PREFS_STORE_OK
  } catch (error) {
    const name = error && error.name ? error.name : ''
    if (name === 'QuotaExceededError' || name === 'NS_ERROR_DOM_QUOTA_REACHED') {
      return PREFS_STORE_QUOTA_EXCEEDED
    }
    if (name === 'SecurityError') {
      return PREFS_STORE_PERMISSION_DENIED
    }
    return PREFS_STORE_IO_ERROR
  }
}

function createAudioCounters() {
  return {
    silentFrames: 0,
    audioUnderflow: 0,
    drainedFrames: 0,
  }
}

function writeMixedAudio(event, mixed, counters) {
  const buffer = event.outputBuffer
  const frames = buffer.length
  let peak = 0
  let drained = 0
  for (let frame = 0; frame < frames; frame += 1) {
    const left = mixed && mixed.length > frame * OUTPUT_CHANNELS
      ? mixed[frame * OUTPUT_CHANNELS]
      : 0
    const right = mixed && mixed.length > frame * OUTPUT_CHANNELS + 1
      ? mixed[frame * OUTPUT_CHANNELS + 1]
      : 0
    buffer.getChannelData(0)[frame] = left
    buffer.getChannelData(1)[frame] = right
    const magnitude = Math.max(Math.abs(left), Math.abs(right))
    if (magnitude > peak) {
      peak = magnitude
    }
    if (magnitude > 1e-8) {
      drained += 1
    }
  }
  counters.drainedFrames += drained
  const silent = frames - drained
  counters.silentFrames += silent
  if (silent > 0 && drained === 0) {
    counters.audioUnderflow += 1
  }
}

function ensurePageAudioContext(state) {
  if (state.context) {
    return state.context
  }
  const Native = window.AudioContext || window.webkitAudioContext
  if (typeof Native !== 'function') {
    throw new Error('the page exposes no AudioContext constructor')
  }
  state.context = new Native()
  const resume = () => {
    if (state.context && state.context.state !== 'running') {
      const result = state.context.resume()
      if (result && typeof result.then === 'function') {
        result.catch(() => {})
      }
    }
  }
  window.addEventListener('pointerdown', resume, false)
  window.addEventListener('keydown', resume, false)
  return state.context
}

function installAudioWbg() {
  if (globalThis.__unitasAudioWbg) {
    return globalThis.__unitasAudioWbg
  }

  const heap = [undefined]
  const counters = createAudioCounters()
  const state = { context: null, pullHost: null, processor: null }

  const add = (value) => {
    heap.push(value)
    return heap.length - 1
  }
  const get = (index) => heap[index]
  const ensureContext = () => ensurePageAudioContext(state)

  const startPull = (host) => {
    state.pullHost = host
    const context = ensureContext()
    if (state.processor) {
      return
    }
    state.processor = context.createScriptProcessor(
      SCRIPT_BLOCK_FRAMES,
      OUTPUT_CHANNELS,
      OUTPUT_CHANNELS,
    )
    state.processor.onaudioprocess = (event) => {
      let mixed = null
      if (state.pullHost && typeof state.pullHost.MixAudio === 'function') {
        mixed = state.pullHost.MixAudio(event.outputBuffer.length)
      }
      writeMixedAudio(event, mixed, counters)
    }
    state.processor.connect(context.destination)
  }

  const invoke = (stem, args) => {
    try {
      if (stem === '__wbg_new' || stem.indexOf('__wbg_new_') === 0) {
        return add(ensureContext())
      }
      if (stem === '__wbg_instanceof_AudioContext' || stem === '__wbg_instanceof_BaseAudioContext') {
        return get(args[0]) instanceof (window.AudioContext || window.webkitAudioContext) ? 1 : 0
      }
      if (stem === '__wbg_instanceof_Window') {
        return get(args[0]) === window ? 1 : 0
      }
      if (stem === '__wbg_window' || stem === '__wbg_static_accessor_WINDOW') {
        return add(window)
      }
      if (stem === '__wbg_destination') {
        return add(get(args[0]).destination)
      }
      if (stem === '__wbg_sampleRate' || stem === '__wbg_currentTime') {
        return get(args[0])[stem === '__wbg_sampleRate' ? 'sampleRate' : 'currentTime']
      }
      if (stem === '__wbg_state') {
        const value = get(args[0]).state
        return add(value)
      }
      if (stem === '__wbg_resume' || stem === '__wbg_suspend' || stem === '__wbg_close') {
        const method = stem.slice('__wbg_'.length)
        const result = get(args[0])[method]()
        return result && typeof result.then === 'function' ? add(result) : 0
      }
      if (stem === '__wbg_createScriptProcessor') {
        const node = get(args[0]).createScriptProcessor(args[1], args[2], args[3])
        return add(node)
      }
      if (stem === '__wbg_set_onaudioprocess' || stem === '__wbg_onaudioprocess') {
        if (stem === '__wbg_set_onaudioprocess') {
          get(args[0]).onaudioprocess = get(args[1])
          return 0
        }
        return add(get(args[0]).onaudioprocess)
      }
      if (stem === '__wbg_connect') {
        get(args[0]).connect(get(args[1]))
        return add(get(args[0]))
      }
      if (stem === '__wbg_disconnect') {
        get(args[0]).disconnect()
        return 0
      }
      if (stem === '__wbg_outputBuffer') {
        return add(get(args[0]).outputBuffer)
      }
      if (stem === '__wbg_copyToChannel') {
        get(args[0]).copyToChannel(get(args[1]), args[2])
        return 0
      }
      if (stem === '__wbg_addEventListener' || stem === '__wbg_removeEventListener') {
        const method = stem.slice('__wbg_'.length)
        get(args[0])[method](get(args[1]), get(args[2]), args[3])
        return 0
      }
      if (stem.indexOf('__wbg_instanceof_') === 0) {
        return 1
      }
      return 0
    } catch (_error) {
      return 0
    }
  }

  const api = {
    invoke,
    startPull,
    counters,
    ensureContext,
  }
  globalThis.__unitasAudioWbg = api
  return api
}


function publishState(booted, frameCount, error, host) {
  const live = Boolean(host) && typeof host.KeyState === 'function'
  const counters = globalThis.__unitasAudioWbg ? globalThis.__unitasAudioWbg.counters : null
  window.__unitas = {
    booted: booted,
    frameCount: frameCount,
    error: error,
    keyState: live ? host.KeyState() : 0,
    lastPointer: live ? { x: host.LastPointerX(), y: host.LastPointerY() } : { x: 0, y: 0 },
    presentStatus: live ? host.PresentStatus() : 0,
    bodyMotionFrames: live && typeof host.BodyMotionFrames === 'function' ? host.BodyMotionFrames() : 0,
    nativeProfilerMs: live ? host.NativeProfilerMs() : 0,
    audioSilentFrames: counters ? counters.silentFrames : 0,
    audioUnderflow: counters ? counters.audioUnderflow : 0,
    drainedFrames: counters ? counters.drainedFrames : 0,
    prefsLoaded: live && typeof host.PrefsLoaded === 'function' ? host.PrefsLoaded() : false,
    prefsLoadFailureReason: live && typeof host.PrefsLoadFailureReason === 'function' ? host.PrefsLoadFailureReason() : 0,
    setPreference: (key, value) => live && typeof host.SetPreference === 'function' ? host.SetPreference(key, value) : 0,
    getPreference: (key) => live && typeof host.GetPreference === 'function' ? host.GetPreference(key) : '',
    mouseButtons: live && typeof host.MouseButtonState === 'function'
      ? [host.MouseButtonState(0), host.MouseButtonState(1), host.MouseButtonState(2)]
      : [0, 0, 0],
  }
}

async function boot() {
  installAudioWbg()
  let identity
  try {
    identity = await readProjectIdentity()
  } catch (thrown) {
    publishState(false, 0, thrown.message, null)
    return
  }
  const prefsStorageKey = derivePrefsStorageKey(identity.company, identity.product)
  let sceneBytes
  let sceneUrl
  try {
    sceneUrl = await resolveSceneUrl()
    sceneBytes = await readScene(sceneUrl)
  } catch (thrown) {
    publishState(false, 0, thrown.message, null)
    return
  }

  const canvas = resolveCanvas()
  const runtime = await (canvas
    ? dotnet.withModuleConfig({ canvas }).create()
    : dotnet.create())
  runtime.setModuleImports('main.js', {
    UnitasWeb: {
      host: {
        sceneBytes: () => sceneBytes,
        sceneUrl: () => sceneUrl,
        fetchBytesBase64: (url) => fetchBytesBase64(url),
        audioSilentFrames: () => (globalThis.__unitasAudioWbg ? globalThis.__unitasAudioWbg.counters.silentFrames : 0),
        audioUnderflow: () => (globalThis.__unitasAudioWbg ? globalThis.__unitasAudioWbg.counters.audioUnderflow : 0),
        drainedFrames: () => (globalThis.__unitasAudioWbg ? globalThis.__unitasAudioWbg.counters.drainedFrames : 0),
        prefsRead: () => readPrefsStore(prefsStorageKey),
        prefsWrite: (content) => writePrefsStore(prefsStorageKey, content),
      }
    }
  })

  const config = runtime.getConfig()
  const exports = await runtime.getAssemblyExports(config.mainAssemblyName)
  const exitCode = await runtime.runMain(config.mainAssemblyName, [])
  const host = exports.Unitas.PlayerHost.Web.Host
  let pollGamepad = () => {}
  if (exitCode !== 0) {
    publishState(false, 0, 'the managed host failed to boot', host)
  } else {
    installAudioWbg().startPull(host)
    publishState(true, 0, null, host)
    attachInput(host)
    installAutoSave(host)
    attachWindowState(host)
    pollGamepad = attachGamepad(host)
  }

  let previous = null
  let frameCount = 0
  let failure = null
  const frame = (timestamp) => {
    let delta = 0
    if (previous !== null) {
      delta = (timestamp - previous) / 1000
    }
    previous = timestamp
    if (!(delta >= 0)) {
      delta = 0
    }
    if (delta > MAX_DELTA_SECONDS) {
      delta = MAX_DELTA_SECONDS
    }
    pollGamepad()
    try {
      const ticked = host.Tick(delta)
      if (ticked < 0) {
        failure = 'the engine tick failed'
      } else {
        frameCount = ticked
      }
    } catch (thrown) {
      failure = 'the engine tick threw: ' + thrown
    }
    publishState(window.__unitas.booted, frameCount, failure, host)
    window.requestAnimationFrame(frame)
  }
  window.requestAnimationFrame(frame)
}

await boot()
