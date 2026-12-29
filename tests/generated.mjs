// Measure programs compiled by the browser, independently of the tab.
import {execute} from './wasi.mjs';
import {spawnSync} from 'node:child_process';
import assert from 'node:assert/strict';

export function memory(bytes, cases) {
  const module = new WebAssembly.Module(bytes);
  const peaks = [];
  for (const [arg, expected] of cases) {
    const text = execute(module, ['program', String(arg)], [], undefined, size => peaks.push(size));
    assert.equal(text, expected + '\n');
  }
  console.log('Linear memory (bytes)', peaks);
  return peaks;
}

// Pinned Wasmtime counts. Binary search only when intentionally updating.
// Check the complete answer and prove that even one unit less traps.
export function fibonacci(path) {
  const samples = [[0,27271],[1,27623],[2,30112],[20,75701],[40,125704],[80,225862],
    [90,250954],[100,418569],[200,1755062],[400,4639540],[800,11415975],[1000,15131808]];
  for (const [n, cost] of samples) {
    let a = 0n, b = 1n;
    for (let i = 0; i < n; i++) [a,b] = [b,a+b];
    const probe = fuel => spawnSync(process.env.WASMTIME,
      ['run','--argv0','program','-C','cache=n','-W','fuel='+fuel,path,String(n)], {encoding:'utf8'});
    const result = probe(cost);
    assert.equal(result.status,0,result.stderr);
    assert.equal(result.stdout,String(a)+'\n');
    const below = probe(cost-1);
    assert.notEqual(below.status,0);
    assert.match(below.stderr,/all fuel consumed/);
  }
}
