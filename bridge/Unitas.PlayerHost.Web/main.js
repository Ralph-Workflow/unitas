import { dotnet } from './_framework/dotnet.js'

const MAX_DELTA_SECONDS = 0.1
const CANVAS_ID = 'unitas-canvas'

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

// The emscripten EGL emulation binds the module's GL calls to the context the
// page created, so the context exists before the module loads.
function createCanvasContext() {
  if (typeof document === 'undefined') {
    return
  }

  const canvas = document.getElementById(CANVAS_ID)
  if (!canvas) {
    return
  }

  // Emscripten's EGL presents through Module.canvas; name the page canvas
  // before the module loads so GLES binds the same WebGL2 context.
  globalThis.Module = globalThis.Module || {}
  globalThis.Module.canvas = canvas
  canvas.getContext('webgl2', { alpha: false, antialias: true, depth: true })
}

// The runtime owns the input state; the page only forwards the DOM events.
function attachInput(host) {
  if (typeof window.addEventListener !== 'function') {
    return
  }

  window.addEventListener('keydown', (event) => host.OnKey(event.keyCode, true))
  window.addEventListener('keyup', (event) => host.OnKey(event.keyCode, false))

  if (typeof document === 'undefined') {
    return
  }

  const canvas = document.getElementById(CANVAS_ID)
  if (canvas) {
    canvas.addEventListener('pointermove', (event) => host.OnPointerMove(event.clientX, event.clientY))
  }
}

function publishState(booted, frameCount, error, host) {
  // A host without the state getters keeps the published defaults.
  const live = Boolean(host) && typeof host.KeyState === 'function'
  window.__unitas = {
    booted: booted,
    frameCount: frameCount,
    error: error,
    keyState: live ? host.KeyState() : 0,
    lastPointer: live ? { x: host.LastPointerX(), y: host.LastPointerY() } : { x: 0, y: 0 },
    presentStatus: live ? host.PresentStatus() : 0,
    nativeProfilerMs: live ? host.NativeProfilerMs() : 0
  }
}

async function boot() {
  let sceneBytes
  try {
    const url = await resolveSceneUrl()
    sceneBytes = await readScene(url)
  } catch (thrown) {
    publishState(false, 0, thrown.message, null)
    return
  }

  createCanvasContext()

  const runtime = await dotnet.create()
  runtime.setModuleImports('main.js', {
    UnitasWeb: {
      host: {
        sceneBytes: () => sceneBytes
      }
    }
  })

  const config = runtime.getConfig()
  const exports = await runtime.getAssemblyExports(config.mainAssemblyName)
  const exitCode = await runtime.runMain(config.mainAssemblyName, [])
  const host = exports.Unitas.PlayerHost.Web.Host
  if (exitCode !== 0) {
    publishState(false, 0, 'the managed host failed to boot', host)
  } else {
    publishState(true, 0, null, host)
    attachInput(host)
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
    try {
      const ticked = host.Tick(delta)
      if (ticked < 0) {
        failure = 'the engine tick failed'
      } else {
        frameCount = ticked
      }
    } catch (thrown) {
      // One bad frame must not end the session: keep the animation-frame chain
      // alive and report the failure through the published state.
      failure = 'the engine tick threw: ' + thrown
    }
    publishState(window.__unitas.booted, frameCount, failure, host)
    window.requestAnimationFrame(frame)
  }
  window.requestAnimationFrame(frame)
}

await boot()
