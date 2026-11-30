// Focused test for the browser player's animation-frame loop and its binary
// cooked-scene boot. Usage: node frameLoop.test.mjs <path to main.js>
import { registerHooks } from 'node:module';
import { pathToFileURL } from 'node:url';

let failures = 0;
function check(name, condition) {
  if (condition) {
    console.log('PASS: ' + name);
    return;
  }
  failures += 1;
  console.log('FAIL: ' + name);
}

const playerPath = process.argv[2];
if (!playerPath) {
  console.error('FAIL: the frame loop test needs the path to the browser player bootstrap');
  process.exit(1);
}

const SCENE_URL = 'Pkg_Data/Cooked/scene-0123456789abcdef.ucsn';
// 'unitas-cooked' — exact bytes the bootstrap must hand to the runtime import.
const SCENE_BYTES = [0x75, 0x6e, 0x69, 0x74, 0x61, 0x73, 0x2d, 0x63, 0x6f, 0x6f, 0x6b, 0x65, 0x64];

// The browser player imports the .NET runtime from the published app; the test
// stubs that import and drives the loop with a fake frame source.
const DOTNET_STUB = 'export const dotnet = { create: async () => globalThis.__unitasRuntime }\n';
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.endsWith('dotnet.js')) {
      return {
        url: 'data:text/javascript,' + encodeURIComponent(DOTNET_STUB),
        shortCircuit: true,
      };
    }
    return nextResolve(specifier, context);
  },
});

let moduleImports = null;
let runCount = 0;
const frames = [];

function resetGlobals(search, fetchRoutes) {
  frames.length = 0;
  moduleImports = null;
  globalThis.window = {
    location: { search },
    requestAnimationFrame(callback) {
      frames.push(callback);
      return frames.length;
    },
  };
  globalThis.fetch = async (url) => {
    const route = fetchRoutes[url];
    return route === undefined ? { ok: false, status: 404 } : route;
  };
  globalThis.__unitasTick = () => 0;
  globalThis.__unitasRuntime = {
    setModuleImports(name, imports) {
      moduleImports = imports;
    },
    getConfig: () => ({ mainAssemblyName: 'Unitas.PlayerHost.Web.dll' }),
    getAssemblyExports: async () => ({
      Unitas: {
        PlayerHost: {
          Web: {
            Host: {
              Tick: (delta) => globalThis.__unitasTick(delta),
            },
          },
        },
      },
    }),
    runMain: async () => 0,
  };
}

// The cache-busting query gives every scenario a fresh copy of the bootstrap.
async function boot(search, fetchRoutes) {
  resetGlobals(search, fetchRoutes);
  runCount += 1;
  await import(pathToFileURL(playerPath).href + '?run=' + runCount);
  return {
    frames,
    imports: moduleImports,
    state: () => globalThis.window.__unitas,
  };
}

function runFrame(timestamp) {
  const callback = frames.shift();
  if (callback === undefined) {
    throw new Error('the player stopped scheduling animation frames');
  }
  callback(timestamp);
}

// The good path through scene.url: the packaged artifact resolves and its
// bytes reach the runtime import.
const good = await boot('', {
  'scene.url': { ok: true, text: async () => SCENE_URL + '\n' },
  [SCENE_URL]: { ok: true, arrayBuffer: async () => Uint8Array.from(SCENE_BYTES).buffer },
});
const handedOver = good.imports.UnitasWeb.host.sceneBytes();
check('the player hands the runtime a Uint8Array', handedOver instanceof Uint8Array);
check(
  'the player hands the runtime the exact cooked bytes',
  handedOver.length === SCENE_BYTES.length && SCENE_BYTES.every((byte, index) => handedOver[index] === byte),
);
check('the player no longer publishes scene text', good.imports.UnitasWeb.host.sceneText === undefined);
check('the good boot publishes booted', good.state().booted === true);
check('the good boot publishes no error', good.state().error === null);
check('the player schedules the first animation frame', good.frames.length === 1);

globalThis.__unitasTick = () => 1;
runFrame(16);
check('a good frame publishes the frame count', good.state().frameCount === 1);
check('a good frame publishes no error', good.state().error === null);
check('a good frame keeps the animation-frame chain', good.frames.length === 1);

globalThis.__unitasTick = () => {
  throw new Error('the engine exploded');
};
runFrame(32);
check(
  'a throwing frame publishes the failure',
  typeof good.state().error === 'string' && good.state().error.includes('the engine tick threw'),
);
check('a throwing frame keeps the frame count', good.state().frameCount === 1);
check('a throwing frame keeps the animation-frame chain', good.frames.length === 1);

globalThis.__unitasTick = () => -1;
runFrame(48);
check('a failed tick publishes the failure', good.state().error === 'the engine tick failed');
check('a failed tick keeps the frame count', good.state().frameCount === 1);
check('a failed tick keeps the animation-frame chain', good.frames.length === 1);

globalThis.__unitasTick = () => 2;
runFrame(64);
check('a later good frame advances the frame count', good.state().frameCount === 2);
check('a later good frame keeps the published failure', good.state().error === 'the engine tick failed');

// The ?scene= parameter path feeds the same binary import.
const parameterized = await boot('?scene=' + encodeURIComponent(SCENE_URL), {
  [SCENE_URL]: { ok: true, arrayBuffer: async () => Uint8Array.from(SCENE_BYTES).buffer },
});
check(
  'the scene parameter boot passes bytes through sceneBytes',
  parameterized.imports.UnitasWeb.host.sceneBytes() instanceof Uint8Array,
);
check('the scene parameter boot publishes booted', parameterized.state().booted === true);
check('the scene parameter boot schedules the frame chain', parameterized.frames.length === 1);

// A missing or failing scene.url is a hard boot failure naming the artifact.
const missingSceneUrl = await boot('', {});
check('a missing scene.url fails the boot', missingSceneUrl.state().booted === false);
check(
  'a missing scene.url names the artifact',
  typeof missingSceneUrl.state().error === 'string' && missingSceneUrl.state().error.includes('scene.url'),
);
check('a missing scene.url schedules no frames', missingSceneUrl.frames.length === 0);

const failingSceneUrl = await boot('', {
  'scene.url': { ok: false, status: 500 },
});
check('a failing scene.url fails the boot', failingSceneUrl.state().booted === false);
check(
  'a failing scene.url names the artifact',
  typeof failingSceneUrl.state().error === 'string' && failingSceneUrl.state().error.includes('scene.url'),
);
check('a failing scene.url schedules no frames', failingSceneUrl.frames.length === 0);

const emptySceneUrl = await boot('', {
  'scene.url': { ok: true, text: async () => '   \n' },
});
check('an empty scene.url fails the boot', emptySceneUrl.state().booted === false);
check(
  'an empty scene.url names the artifact',
  typeof emptySceneUrl.state().error === 'string' && emptySceneUrl.state().error.includes('scene.url'),
);
check('an empty scene.url schedules no frames', emptySceneUrl.frames.length === 0);

// A failing cooked-content download names the artifact URL.
const failingScene = await boot('?scene=' + encodeURIComponent(SCENE_URL), {});
check('a failing scene download fails the boot', failingScene.state().booted === false);
check(
  'a failing scene download names the URL',
  typeof failingScene.state().error === 'string' && failingScene.state().error.includes(SCENE_URL),
);
check('a failing scene download schedules no frames', failingScene.frames.length === 0);

process.exit(failures === 0 ? 0 : 1);
