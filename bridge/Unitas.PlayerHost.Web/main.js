import { dotnet } from './_framework/dotnet.js'

const MAX_DELTA_SECONDS = 0.1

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
    return ''
  }
  return (await response.text()).trim()
}

async function readScene(url) {
  const response = await fetch(url)
  if (!response.ok) {
    throw new Error('failed to download the scene ' + url + ' (HTTP ' + response.status + ')')
  }
  return await response.text()
}

function publishState(booted, frameCount, error) {
  window.__unitas = {
    booted: booted,
    frameCount: frameCount,
    error: error
  }
}

const url = await resolveSceneUrl()
const sceneText = url ? await readScene(url) : ''

const runtime = await dotnet.create()
runtime.setModuleImports('main.js', {
  UnitasWeb: {
    host: {
      sceneText: () => sceneText
    }
  }
})

const config = runtime.getConfig()
const exports = await runtime.getAssemblyExports(config.mainAssemblyName)
const exitCode = await runtime.runMain(config.mainAssemblyName, [])
if (exitCode !== 0) {
  publishState(false, 0, 'the managed host failed to boot')
} else {
  publishState(true, 0, null)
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
    const ticked = exports.Unitas.PlayerHost.Web.Host.Tick(delta)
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
  publishState(window.__unitas.booted, frameCount, failure)
  window.requestAnimationFrame(frame)
}
window.requestAnimationFrame(frame)
