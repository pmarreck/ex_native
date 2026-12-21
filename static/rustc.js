import { WASI, File, OpenFile, Directory, PreopenDirectory, ConsoleStdout } from './assets/wasi/index.js';

// Build fresh directory entries on every call, reusing immutable file bytes.
export function directory(name, entries) {
  const root = new PreopenDirectory(name, []);
  for (const [path, data] of entries) {
    const parts = path.split('/');
    if (parts.some(p => !p || p === '.' || p === '..')) throw Error('Invalid compiler path');
    let at = root.dir;
    const leaf = parts.pop();
    for (const key of parts) {
      if (!at.contents.has(key)) at.contents.set(key, new Directory([]));
      at = at.contents.get(key);
    }
    if (at.contents.has(leaf)) throw Error('Duplicate compiler file ' + path);
    at.contents.set(leaf, new File(data, {readonly: true}));
  }
  return root;
}

function browserThread(url, message, receive, fail) {
  const worker = new Worker(url, {type: 'module'});
  worker.onmessage = event => receive(event.data);
  worker.onerror = event => {
    // Don't propagate a failed rustc subthread to the editor's job worker.
    event.preventDefault();
    fail(event.message || 'Rust compiler thread stopped');
  };
  worker.onmessageerror = () => fail('Cannot read compiler thread response');
  try {
    worker.postMessage(message);
    return () => worker.terminate();
  } catch (error) {
    worker.terminate();
    throw error;
  }
}

const target = ['--sysroot', '/sysroot', '-Zunstable-options', '--target', 'wasm32-wasip1',
  '-Zthreads=1', '-Ccodegen-units=1', '-Cpanic=abort', '--cap-lints', 'allow'];

// Only the compiler gets the sysroot. Generated programs run in a separate
// WASI instance without any preopened directories or compiler environment.
export async function compileRust(toolchain, inputs, args, spawnWorker = browserThread.bind(null, toolchain.workerURL)) {
  const work = directory('/work', inputs);
  let log = '';
  const decoder = new TextDecoder();
  const capture = () => new ConsoleStdout(bytes => {
    log += decoder.decode(bytes.slice(), {stream: true});
    if (log.length > 131072) throw Error('Compiler diagnostics exceed 128 KiB');
  });
  const wasi = new WASI(['rustc', ...target, ...args], ['RUSTC_BOOTSTRAP=1'], [
    new OpenFile(new File([])), capture(), capture(),
    new PreopenDirectory('/', [['tmp', new Directory([])]]),
    directory('/sysroot', toolchain.sysroot), work
  ], {debug: false});
  const memory = new WebAssembly.Memory({initial: 2048, maximum: 16384, shared: true});
  wasi.initialize({exports: {memory}});
  let next = 0;
  const live = new Map();
  const {promise, resolve, reject} = Promise.withResolvers();
  function spawn(arg) {
    if (live.size >= 12) return -1;
    const id = next++;
    const signal = new Int32Array(new SharedArrayBuffer(8));
    function receive({name, args}) {
      if (!live.has(id)) return;
      try {
        if (name === 'complete' || name === 'proc_exit') {
          if (name === 'proc_exit' && args[0] !== 0) reject(Error(log || 'rustc exited with status ' + args[0]));
          if (id === 0) resolve();
          live.get(id)();
          live.delete(id);
          return;
        }
        const result = name === 'spawn' ? spawn(args[0]) : wasi.wasiImport[name](...args);
        Atomics.store(signal, 1, result || 0);
        Atomics.store(signal, 0, 1);
        Atomics.notify(signal, 0);
      } catch (error) {
        reject(error);
      }
    }
    const message = {module: toolchain.module, memory, id, arg, signal};
    live.set(id, spawnWorker(message, receive, error => reject(Error(log + '\n' + error))));
    return id;
  }
  try {
    spawn(0);
    await promise;
    return work.dir.contents;
  } finally {
    for (const terminate of live.values()) terminate();
    live.clear();
  }
}

export async function linkProgram(toolchain, source, manifest, spawnWorker) {
  const args = ['/work/main.rs', '--edition', '2024',
    // These language and library features stabilized after the WASI compiler pin.
    '-Zcrate-attr=feature(let_chains,slice_as_chunks,unsigned_is_multiple_of)',
    '-Ldependency=/work', '-Lnative=/work', '-Cstrip=symbols',
    '-Clink-arg=--max-memory=67108864', '-o', '/work/program.wasm'];
  for (const name of ['ibig', 'libm', 'core_math_rs']) {
    if (manifest.split('\n').some(line => line.startsWith(name + ' = '))) {
      args.push('--extern', name + '=/work/lib' + name + '.rlib');
    }
  }
  const files = await compileRust(toolchain, [...toolchain.libs, ['main.rs', source]], args, spawnWorker);
  const wasm = files.get('program.wasm')?.data;
  if (!wasm?.length) throw Error('rustc did not produce a WASI executable.');
  return wasm;
}
