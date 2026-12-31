// 画面（WebAssembly）を起こす。stopwatch_view.js と stopwatch_view_bg.wasm は、画面の crate を build した物（ci/build-web.sh）。
// 起こせなかった時（画面がまだ build されていない・ブラウザが WebAssembly を動かせない など）は、訳を出し、
// body の data-state を error にする。
import init, { WebHandle } from './stopwatch_view.js';

const canvas = document.getElementById('screen');
try {
  await init();
  const handle = new WebHandle();
  await handle.start(canvas);
} catch (error) {
  console.error(error);
  canvas.hidden = true;
  const message = document.getElementById('message');
  message.textContent = `画面を起動できません: ${error?.message ?? error}`;
  message.hidden = false;
  document.body.dataset.state = 'error';
}
