import { WASI, File, OpenFile, PreopenDirectory, ConsoleStdout } from './assets/wasi/index.js';

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const limit = 8 * 1024 * 1024;

async function resource(name) {
  const response = await fetch('./assets/' + name);
  if (!response.ok) throw Error('Could not load ' + name + ' (HTTP ' + response.status + ').');
  return response;
}

function stream() {
  const decode = new TextDecoder();
  let text = '';
  const fd = new ConsoleStdout(bytes => {
    text += decode.decode(bytes, {stream: true});
    if (text.length > 131072) {
      text = text.slice(0, 131072);
      throw Error('Output exceeds the playground limit.');
    }
  });
  return {fd, read: () => text + decode.decode()};
}

let compiler;
async function execute(module, args, files, env = []) {
  const out = stream(), err = stream();
  const fds = [new OpenFile(new File([])), out.fd, err.fd];
  if (files) fds.push(files);
  const wasi = new WASI(args, env, fds, {debug: false});
  const instance = await WebAssembly.instantiate(module, {wasi_snapshot_preview1: wasi.wasiImport});
  try {
    const code = wasi.start(instance);
    return {code, output: out.read() + err.read()};
  } catch (error) {
    const prefix = files ? 'Compiler trap' : 'Runtime error';
    return {code: files ? -1 : 1, output: out.read() + err.read() + '\n' + prefix + ': ' + error.message};
  }
}

async function build({source, argument, promote}) {
  if (source.length > 32768 || argument.length > 1024 || argument.includes('\0')) {
    throw Error('Use at most 32,768 source characters and 1,024 argument characters. Arguments cannot contain NUL.');
  }
  // Only the immutable compiler module survives a job. Memory, files and instances are fresh.
  compiler ??= await WebAssembly.compile(await (await resource('exn.wasm')).arrayBuffer());
  const root = new PreopenDirectory('.', new Map([['main.ex', new File(encoder.encode(source))]]));
  const compilation = await execute(compiler, ['exn', 'emit-rust', 'main.ex', '--native', '--out-dir', 'rust'], root,
    ['EXN_BROWSER=1', 'EXN_BROWSER_INTEGERS=' + (promote ? 'promote' : 'checked')]);
  if (compilation.code) return {...compilation, output: 'Compiler error\n' + compilation.output};
  const files = root.dir.contents.get('rust').contents;
  const main = files.get('src').contents.get('main.rs').data;
  const report = files.get('reachability.json').data;
  if (main.length + report.length > limit) throw Error('Generated files exceed 8 MiB. Try a smaller example.');
  const generated = {rust: decoder.decode(main), report: decoder.decode(report)};
  const error = files.get('wasm-error.txt');
  if (error) return {...generated, code: -2, output: 'Wasm generation failed\n' + decoder.decode(error.data)};
  const wasm = files.get('program.wasm')?.data;
  if (!wasm) throw Error('Missing generated WebAssembly. Reload to update the compiler.');
  try {
    const program = await WebAssembly.compile(wasm);
    const execution = await execute(program, ['program', argument]);
    return {...execution, ...generated, wasm, bytes: wasm.byteLength, output: compilation.output + execution.output};
  } catch (error) {
    return {...generated, code: -3, output: compilation.output + 'WebAssembly error: ' + error.message};
  }
}

self.onmessage = async ({data}) => {
  try {
    self.postMessage({id: data.id, ...await build(data)});
  } catch (error) {
    self.postMessage({id: data.id, code: -1, output: error.message || String(error)});
  }
};
