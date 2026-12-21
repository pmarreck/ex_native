// A Wasm memory can grow but cannot shrink. Its final capacity in each
// fresh process captures the high-water mark, including allocator slack.
import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
import {build,execute} from './wasi.mjs';

const read = path => readFileSync(new URL(path,import.meta.url),'utf8');
const compiler = new WebAssembly.Module(readFileSync(process.argv[2]));
const recursion = read('./collection.ex');
const retained = read('./retained.ex');
const pressure = read('./pressure.ex');
const pi = read('../samples/pi.ex');
const policies = ['adaptive','compact','arena'];
const compile = (source,gc) => build(compiler,source,'promote',gc);
const run = (program,arg,observe) => execute(program,['program',String(arg)],[],undefined,observe);
const memoryError = /Runtime error: program exceeded the term memory limit/;
assert.throws(()=>compile(recursion,'invalid'),/EXN_BROWSER_GC must be/);
const standard = compile(recursion);
const cases = [];
for (const gc of policies) {
  const bytes = compile(recursion,gc);
  if (gc === 'adaptive') assert.deepEqual(standard,bytes);
  const program = new WebAssembly.Module(bytes);
  const peaks = [];
  for (const n of [1000,4000,12000,12500]) {
    if (gc === 'arena' && n === 12500) {
      assert.throws(()=>run(program,n),memoryError);
      continue;
    }
    const output = run(program,n,size=>peaks.push(size));
    const expected = '{{:s, [0]}, {{{:s, [0]}, [1, 3]}, {{:s, [0]}, [1, 3]}}, '+(n+n*(n+1)/2)+', {:s, [0]}}\n';
    assert.equal(output,expected);
    if (n === 12000) cases.push({gc,program,n,expected,samples:[]});
  }
  console.log({gc,bytes:bytes.length,peaks});
  if (gc !== 'arena') {
    assert(Math.max(...peaks) <= 2*1024*1024);
    assert.equal(peaks.at(-1),peaks[0]);
    assert.throws(()=>run(program,14000),/operation limit exceeded/);
  } else {
    assert(peaks[2]>peaks[0]);
  }

  // Retaining 4500 distinct 4 KiB strings must still trip the payload cap.
  const live = new WebAssembly.Module(compile(retained,gc));
  assert.equal(run(live,'x'.repeat(32)),'x'.repeat(128)+'\n');
  const mid = 'x'.repeat(768);
  if (gc === 'arena') {
    assert.throws(()=>run(live,mid),memoryError);
  } else {
    assert.equal(run(live,mid),mid.repeat(4)+'\n');
    // Same iteration count. Only the larger graph leaves too little
    // space between collections, repeatedly retracing 4,088 roots.
    const near = new WebAssembly.Module(compile(pressure,gc));
    assert.equal(run(near,'x'.repeat(512)),'x'.repeat(2048)+'\n');
    assert.throws(()=>run(near,'x'.repeat(1024)),/garbage collection work limit exceeded/);
  }
  assert.throws(()=>run(live,'x'.repeat(1024)),memoryError);

  const stream = new WebAssembly.Module(compile(pi,gc));
  if (gc === 'arena') {
    assert.throws(()=>run(stream,1000),memoryError);
  } else {
    const peaks = [];
    for (const n of [200,500,1000]) {
      const output = run(stream,n,size=>peaks.push(size));
      assert.equal(output.length,n+3);
      assert(output.startsWith('3.14159265358979323846'));
    }
    console.log({gc,pi:peaks});
    assert(Math.max(...peaks) <= 2*1024*1024);
  }
}

// Optional CPU observations. Alternate order and check every answer.
// One thread runs the program. Exclude source and module compilation.
if (process.argv.includes('--measure')) {
  function batch({program,n,expected},count) {
    const outputs = new Array(count);
    const before = process.threadCpuUsage();
    for (let i=0;i<count;i++) outputs[i]=run(program,n);
    const {user,system}=process.threadCpuUsage(before);
    for (const output of outputs) assert.equal(output,expected);
    assert(user+system>0);
    return (user+system)/count;
  }
  for (const c of cases) batch(c,5);
  for(let i=0;i<11;i++){
    for(const c of cases) c.samples.push(batch(c,5));
    cases.reverse();
  }
  for(const {gc,n,samples} of cases.reverse()){
    samples.sort((a,b)=>a-b);
    console.log(JSON.stringify({gc,n,medianThreadCpuUs:samples[5],samples}));
  }
}
