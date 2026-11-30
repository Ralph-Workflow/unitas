// Focused test for the browser player's animation-frame loop.
// Usage: node frameLoop.test.mjs <path to bridge/Unitas.PlayerHost.Web/main.js>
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

const frames = [];
globalThis.window = {
  location: { search: '?scene=scene.json' },
  requestAnimationFrame(callback) {
    frames.push(callback);
    return frames.length;
  },
};
globalThis.fetch = async () => ({ ok: true, text: async () => 'scene text' });
globalThis.__unitasTick = () => 0;
globalThis.__unitasRuntime = {
  setModuleImports() {},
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

await import(pathToFileURL(playerPath).href);

function runFrame(timestamp) {
  const callback = frames.shift();
  if (callback === undefined) {
    throw new Error('the player stopped scheduling animation frames');
  }
  callback(timestamp);
}

const state = () => globalThis.window.__unitas;

check('the player schedules the first animation frame', frames.length === 1);

globalThis.__unitasTick = () => 1;
runFrame(16);
check('a good frame publishes the frame count', state().frameCount === 1);
check('a good frame publishes no error', state().error === null);
check('a good frame keeps the animation-frame chain', frames.length === 1);

globalThis.__unitasTick = () => {
  throw new Error('the engine exploded');
};
runFrame(32);
check(
  'a throwing frame publishes the failure',
  typeof state().error === 'string' && state().error.includes('the engine tick threw'),
);
check('a throwing frame keeps the frame count', state().frameCount === 1);
check('a throwing frame keeps the animation-frame chain', frames.length === 1);

globalThis.__unitasTick = () => -1;
runFrame(48);
check('a failed tick publishes the failure', state().error === 'the engine tick failed');
check('a failed tick keeps the frame count', state().frameCount === 1);
check('a failed tick keeps the animation-frame chain', frames.length === 1);

globalThis.__unitasTick = () => 2;
runFrame(64);
check('a later good frame advances the frame count', state().frameCount === 2);
check('a later good frame keeps the published failure', state().error === 'the engine tick failed');

process.exit(failures === 0 ? 0 : 1);
