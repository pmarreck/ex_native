// Run with optimized V8 and a single pinned CPU. Report observations, never
// grade timings on shared machines. The compiler is outside the timed region.
import {readFileSync} from 'node:fs';
import {gzipSync} from 'node:zlib';
import assert from 'node:assert/strict';
import {build, execute} from './wasi.mjs';

const compilerBytes = readFileSync(new URL('../docs/assets/exn.wasm',import.meta.url));
const source = readFileSync(new URL('../samples/fibonacci.ex',import.meta.url),'utf8')
  .replace('@max 90','@max 1000');

// O(module bytes) for serialization and compression.
function sizes(bytes) {
  return {bytes: bytes.length, gzip9: gzipSync(bytes,{level:9}).length};
}

// n additions. Checked operands are fixed width. Promoted operands grow
// linearly in n bits, with quadratic total limb work across this recurrence.
function sample(mode,module,n,count) {
  let a = 0n, b = 1n;
  for(let i = 0; i < n; i++) [a,b] = [b,a+b];
  const expected = a.toString()+'\n';
  const args = ['program',String(n)];
  const values = new Array(count);
  const before = process.threadCpuUsage();
  for (let i = 0; i < count; i++) values[i] = execute(module,args);
  const {user,system} = process.threadCpuUsage(before);
  for (const value of values) assert.equal(value,expected,mode+' F('+n+')');
  assert(user + system > 0);
  return (user + system) / count;
}

const compiler = new WebAssembly.Module(compilerBytes);
const cases = [];
console.log({node:process.version,arch:process.arch,platform:process.platform,compiler:sizes(compilerBytes)});
for (const mode of ['checked','promote']) {
  const bytes = build(compiler,source,mode);
  const module = new WebAssembly.Module(bytes);
  console.log({mode,...sizes(bytes)});
  for (const n of (mode === 'checked' ? [0,90] : [0,90,100,1000])) {
    sample(mode,module,n,50);
    cases.push({mode,module,n,times:[]});
  }
}
for (let i = 0; i < 11; i++) {
  for (const c of cases) c.times.push(sample(c.mode,c.module,c.n,100));
  cases.reverse();
}
for(const {mode,n,times} of cases.reverse()) {
  times.sort((a,b)=>a-b);
  console.log(JSON.stringify({mode,n,medianThreadCpuUs:times[5],times}));
}
