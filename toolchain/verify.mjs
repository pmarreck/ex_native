// Exercise the deployable modules without installing rustc on the host.
// The same in-memory filesystem and rustc argument builder run in Chromium.
import {readFileSync as read, writeFileSync, mkdirSync} from 'node:fs';
import {gunzipSync} from 'node:zlib';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
import {nodeThread} from './node-thread.mjs';
import {directory, linkProgram} from '../static/rustc.js';
import {WASI, File, OpenFile, PreopenDirectory, ConsoleStdout} from '../static/assets/wasi/index.js';

const dir = process.argv[2];
const manifest = JSON.parse(read(dir + '/rustc.json'));
function extract({path, size, sha256}) {
  const bytes = read(dir + '/' + path);
  assert.equal(bytes.length, size);
  assert.equal(createHash('sha256').update(bytes).digest('hex'), sha256);
  return gunzipSync(bytes);
}
const pack = extract(manifest.libraries);
const rust = {module: new WebAssembly.Module(extract(manifest.rustc)), libs:new Map(), sysroot:new Map(), core:new Map()};
let offset = 0;
for (const [group, name, len] of manifest.index) {
  assert(!rust[group].has(name));
  rust[group].set(name, pack.subarray(offset, offset + len));
  offset += len;
}
assert.equal(offset, pack.length);
// A Rust type error must reach rustc and must never yield a program.
await assert.rejects(
  linkProgram(rust, Buffer.from('fn main() { let _: u8 = "wrong"; }'), '', nodeThread),
  /error\[E0308\]: mismatched types/
);
const compiler = new WebAssembly.Module(read(dir + '/exn.wasm'));
for (const source of process.argv.slice(3)) {
  const root = new PreopenDirectory('.', [
    ['main.ex', new File(read(source))],
    ['core', directory('core', rust.core).dir]
  ]);
  const stream = () => new ConsoleStdout(chunk => process.stderr.write(chunk));
  const wasi = new WASI(['exn', 'emit-rust', 'main.ex', '--native', '--out-dir', 'rust'],
    ['EXN_CORE_MATH_SOURCE=core'], [new OpenFile(new File([])), stream(), stream(), root], {debug:false});
  assert.equal(wasi.start(new WebAssembly.Instance(compiler, {wasi_snapshot_preview1:wasi.wasiImport})), 0);
  const files = root.dir.contents.get('rust').contents;
  assert(!files.has('program.wasm'));
  const main = files.get('src').contents.get('main.rs').data;
  const cargo = new TextDecoder().decode(files.get('Cargo.toml').data);
  const wasm = await linkProgram(rust, main, cargo, nodeThread);
  assert(WebAssembly.validate(wasm));
  const path = source.split('/').pop().replace(/\.ex$/, '');
  mkdirSync(path);
  writeFileSync(path + '/program.wasm', wasm);
  writeFileSync(path + '/main.rs', main);
  console.log(path, main.length, wasm.length);
}
