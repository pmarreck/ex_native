import {WASI, File, OpenFile, PreopenDirectory, ConsoleStdout} from '../docs/assets/wasi/index.js';

const encoder = new TextEncoder();
const decoder = new TextDecoder();

// One fresh program instance per call. The work includes the WASI shim,
// memory initialization and output capture, with no network or disk access.
export function execute(module,args,env = [],dir,observe) {
  let output = '';
  const stream = () => new ConsoleStdout(bytes => { output += decoder.decode(bytes); });
  const fds = [new OpenFile(new File([])),stream(),stream()];
  if (dir) fds.push(dir);
  const wasi = new WASI(args,env,fds,{debug:false});
  const instance = new WebAssembly.Instance(module,{wasi_snapshot_preview1:wasi.wasiImport});
  const code = wasi.start(instance);
  observe?.(instance.exports.memory.buffer.byteLength);
  if (code !== 0) throw Error(output);
  return output;
}

export function build(compiler,source,mode,gc) {
  const root = new PreopenDirectory('.',new Map([['main.ex',new File(encoder.encode(source))]]));
  const env = ['EXN_BROWSER=1','EXN_BROWSER_INTEGERS='+mode];
  if (gc !== undefined) env.push('EXN_BROWSER_GC='+gc);
  execute(compiler,['exn','emit-rust','main.ex','--native','--out-dir','rust'],env,root);
  const files = root.dir.contents.get('rust').contents;
  if (files.has('wasm-error.txt')) throw Error(decoder.decode(files.get('wasm-error.txt').data));
  return files.get('program.wasm').data;
}
