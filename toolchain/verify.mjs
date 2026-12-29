// Exercise the deployable modules without installing rustc on the host.
// The same in-memory filesystem and rustc argument builder run in Chromium.
import {readFileSync as read, writeFileSync, mkdirSync} from 'node:fs';
import {gunzipSync} from 'node:zlib';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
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
// Give both frontends exactly the same relative input path. The native
// SDK remains outside the browser and is used only as a build-time oracle.
function compareFrontend(path, bytes, expectedCode) {
  mkdirSync(path);
  writeFileSync(path + '/main.ex', bytes);
  const args = ['emit-rust', 'main.ex', '--native', '--out-dir', 'rust'];
  const native = spawnSync('exn', args, {cwd: path});
  if (native.error) throw native.error;
  assert.equal(native.signal, null);
  assert.equal(native.status, expectedCode, native.stderr.toString());
  const root = new PreopenDirectory('.', [
    ['main.ex', new File(bytes)],
    ['core', directory('core', rust.core).dir]
  ]);
  const stdout = [], stderr = [];
  const stream = chunks => new ConsoleStdout(chunk => chunks.push(Buffer.from(chunk)));
  const wasi = new WASI(['exn', ...args], ['EXN_CORE_MATH_SOURCE=core'],
    [new OpenFile(new File([])), stream(stdout), stream(stderr), root], {debug:false});
  const code = wasi.start(new WebAssembly.Instance(compiler, {wasi_snapshot_preview1:wasi.wasiImport}));
  assert.equal(code, native.status, path);
  assert.equal(Buffer.concat(stdout).toString(), native.stdout.toString(), path + ' stdout');
  assert.equal(Buffer.concat(stderr).toString(), native.stderr.toString(), path + ' stderr');
  if (code !== 0) {
    assert.match(native.stderr.toString(), /error\[EXN-/);
    assert(!root.dir.contents.get('rust')?.contents.has('program.wasm'));
    return;
  }
  const files = root.dir.contents.get('rust').contents;
  assert(!files.has('program.wasm'));
  const main = files.get('src').contents.get('main.rs').data;
  assert(Buffer.from(main).equals(read(path + '/rust/src/main.rs')), path + ' Rust source');
  assert(Buffer.from(files.get('reachability.json').data).equals(read(path + '/rust/reachability.json')),
    path + ' reachability');
  const cargo = new TextDecoder().decode(files.get('Cargo.toml').data);
  return {main, cargo};
}

compareFrontend('broken-syntax', Buffer.from('defmodule Broken do\n  def main(, do: 2\nend\n'), 1);
compareFrontend('missing-function', Buffer.from('defmodule Broken do\n  def main, do: absent(2)\nend\n'), 1);
for (const source of process.argv.slice(3)) {
  const path = source.split('/').pop().replace(/\.ex$/, '');
  const {main, cargo} = compareFrontend(path, read(source), 0);
  const wasm = await linkProgram(rust, main, cargo, nodeThread);
  assert(WebAssembly.validate(wasm));
  writeFileSync(path + '/program.wasm', wasm);
  writeFileSync(path + '/main.rs', main);
  console.log(path, main.length, wasm.length);
}
