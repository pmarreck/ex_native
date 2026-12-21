import { directory, linkProgram } from './rustc.js';
import { loadToolchain } from './load-toolchain.js';
import { WASI, File, OpenFile, PreopenDirectory, ConsoleStdout } from './assets/wasi/index.js';

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const limit = 8 * 1024 * 1024;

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

async function compile(source) {
  const root = new PreopenDirectory('.', [
    ['main.ex', new File(encoder.encode(source))],
    ['core', directory('core', compiler.core).dir]
  ]);
  const compilation = await execute(compiler.frontend,
    ['exn', 'emit-rust', 'main.ex', '--native', '--out-dir', 'rust'], root, ['EXN_CORE_MATH_SOURCE=core']);
  if (compilation.code) return {...compilation, output: 'ExNative error\n' + compilation.output};
  const files = root.dir.contents.get('rust').contents;
  const main = files.get('src').contents.get('main.rs').data;
  const manifest = decoder.decode(files.get('Cargo.toml').data);
  const report = files.get('reachability.json').data;
  if (main.length + report.length > limit) throw Error('Generated files exceed 8 MiB. Try a smaller example.');
  const generated = {rust: decoder.decode(main), report: decoder.decode(report)};
  try {
    // This pin parses become but traps in LLVM code generation. Keep
    // the original Rust downloadable and direct callers to the SDK.
    if (generated.rust.startsWith('#![feature(explicit_tail_calls)]')) {
      throw Error('This browser version of rustc cannot compile explicit tail calls between functions. Use the local SDK for this program.');
    }
    const wasm = await linkProgram(compiler, main, manifest);
    const program = await WebAssembly.compile(wasm);
    return {...generated, program, wasm, bytes: wasm.byteLength, output: compilation.output};
  } catch (error) {
    return {...generated, code: -2, output: compilation.output + 'Rust compilation failed\n' + error.message};
  }
}

async function build({id, source, argument}) {
  if (source.length > 32768 || argument.length > 1024 || argument.includes('\0')) {
    throw Error('Use at most 32,768 source characters and 1,024 argument characters. Arguments cannot contain NUL.');
  }
  // Loading the compiler is a one-time worker cost, outside both measurements.
  compiler ??= await loadToolchain((loaded, total) => self.postMessage({id, loaded, total}));
  self.postMessage({id, compiling: true});
  const start = performance.now();
  let built;
  try {
    built = await compile(source);
  } catch (error) {
    return {code: -1, output: error.message || String(error), compileMs: performance.now() - start};
  }
  const {program, ...generated} = built;
  const boundary = performance.now();
  const compileMs = boundary - start;
  if (!program) return {...generated, compileMs};

  // Include fresh instantiation, WASI setup, execution and output capture.
  let execution;
  try {
    execution = await execute(program, ['program', argument]);
  } catch (error) {
    execution = {code: -3, output: 'WebAssembly error: ' + error.message};
  }
  const runMs = performance.now() - boundary;
  return {...generated, ...execution, compileMs, runMs, output: generated.output + execution.output};
}

self.onmessage = async ({data}) => {
  try {
    self.postMessage({id: data.id, ...await build(data)});
  } catch (error) {
    self.postMessage({id: data.id, code: -1, output: error.message || String(error)});
  }
};
