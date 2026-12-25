import { directory, linkProgram } from './rustc.js';
import { loadToolchain } from './load-toolchain.js';
import { File, PreopenDirectory } from './assets/wasi/index.js';
import { execute } from './execute.js';

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const limit = 8 * 1024 * 1024;

let compiler;

async function compile(source) {
  const root = new PreopenDirectory('.', [
    ['main.ex', new File(encoder.encode(source))],
    ['core', directory('core', compiler.core).dir]
  ]);
  const compilation = await execute(compiler.frontend,
    ['exn', 'emit-rust', 'main.ex', '--native', '--out-dir', 'rust'], root, ['EXN_CORE_MATH_SOURCE=core']);
  if (compilation.code) return {code: -1, output: 'ExNative error\n' + compilation.output};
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

self.onmessage = async ({data: {id, source}}) => {
  try {
    compiler ??= await loadToolchain((loaded, total) => self.postMessage({id, loaded, total}));
    self.postMessage({id, compiling: true});
    const start = performance.now();
    let result;
    try {
      result = await compile(source);
    } catch (error) {
      result = {code: -1, output: error.message || String(error)};
    }
    self.postMessage({id, ...result, compileMs: performance.now() - start, runnerURL: compiler.runnerURL});
  } catch (error) {
    self.postMessage({id, code: -1, output: error.message || String(error)});
  }
};
