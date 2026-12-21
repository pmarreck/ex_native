// Deployment compiles pinned reusable libraries, never user programs.
// The browser rustc and these libraries must use the identical compiler.
import {readFileSync as read, writeFileSync, readdirSync, statSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {gzipSync} from 'node:zlib';
import {compileRust} from '../static/rustc.js';
import {nodeThread} from './node-thread.mjs';

function files(dir, prefix = '') {
  const names = readdirSync(dir, {recursive: true}).sort();
  return names.filter(name => statSync(dir + '/' + name).isFile())
    .map(name => [prefix + name, read(dir + '/' + name)]);
}

const {BIGINT, MATH, CORE, PCRE, FLOAT, DEST} = process.env;
const bytes = read('rustc_opt.wasm');
// Compile WASI commands only. Tests, compiler plugins and reactor startup
// objects are never linked by this target. Keep the std dependency graph.
const sysroot = files('sysroot', 'lib/rustlib/wasm32-wasip1/lib/')
  .filter(([name]) => !/\/(?:lib(?:test|proc_macro|getopts|unicode_width)-.*\.rlib|crt1-reactor\.o)$/.test(name));
const rustc = {module: new WebAssembly.Module(bytes), sysroot};
const libs = new Map();
async function library(name, root, edition, extra = []) {
  const source = files(root + '/src', 'src/');
  const output = 'lib' + name + '.rlib';
  const built = await compileRust(rustc, [...libs, ...source], [
    '/work/src/lib.rs', '--edition', edition, '--crate-type', 'rlib', '--crate-name', name,
    ...extra, '-o', '/work/' + output
  ], nodeThread);
  const data = built.get(output).data;
  console.log(name, data.length);
  libs.set(output, data);
}

await library('cfg_if', BIGINT + '/cfg-if-1.0.5', '2018');
await library('static_assertions', BIGINT + '/static_assertions-1.1.0', '2015');
await library('ibig', BIGINT + '/ibig-0.3.6', '2018', ['--cfg', 'feature="std"',
  '--extern', 'cfg_if=/work/libcfg_if.rlib', '--extern', 'static_assertions=/work/libstatic_assertions.rlib']);
await library('libm', MATH + '/libm-0.2.16', '2021', [
  '--cfg', 'feature="arch"', '--cfg', 'arch_enabled', '--cfg', 'optimizations_enabled', '-Copt-level=2']);
await library('core_math_rs', CORE, '2024', ['--extern', 'libm=/work/liblibm.rlib', '-Copt-level=2']);
for (const [path, name] of [[PCRE, 'libpcre2-8.a'], [FLOAT, 'libexnative_float_short.a']]) {
  libs.set(name, read(path + '/lib/' + name));
}
const core = files(CORE + '/src', 'src/');
for (const path of ['Cargo.toml', 'LICENSE', 'NOTICE']) core.push([path, read(CORE + '/' + path)]);

function compress(name, parts) {
  const data = gzipSync(Buffer.concat(parts), {level: 9});
  const sha256 = createHash('sha256').update(data).digest('hex');
  const path = name + '-' + sha256.slice(0, 16) + '.gz';
  writeFileSync(DEST + '/' + path, data);
  return {path, sha256, size: data.length};
}

const index = [];
const payload = [];
for (const [group, entries] of Object.entries({sysroot, libs, core})) {
  for (const [name, data] of entries) {
    index.push([group, name, data.length]);
    payload.push(data);
  }
}
const manifest = {
  rustc: compress('rustc', [bytes]),
  libraries: compress('libraries', payload),
  index
};
writeFileSync(DEST + '/rustc.json', JSON.stringify(manifest) + '\n');
