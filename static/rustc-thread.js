// Worker entry for the main compiler thread and every wasi-threads child.
// The parent owns the WASI descriptors. Only the guest memory and the
// response slot are shared, so file offsets stay consistent across threads.
export function runThread({ module, memory, id, arg, signal }, send) {
  function call(name, ...args) {
    Atomics.store(signal, 0, 0);
    send({ name, args });
    while (!Atomics.load(signal, 0)) Atomics.wait(signal, 0, 0);
    return Atomics.load(signal, 1);
  }

  const imports = {
    env: { memory },
    wasi: { 'thread-spawn': pointer => call('spawn', pointer) },
    wasi_snapshot_preview1: {}
  };
  for (const item of WebAssembly.Module.imports(module)) {
    if (item.module === 'wasi_snapshot_preview1') {
      imports.wasi_snapshot_preview1[item.name] = (...args) => call(item.name, ...args);
    }
  }
  const { exports } = new WebAssembly.Instance(module, imports);
  if (id === 0) exports._start();
  else exports.wasi_thread_start(id, arg);
  send({ name: 'complete' });
}

if (typeof self !== 'undefined') {
  self.onmessage = ({ data }) => runThread(data, message => self.postMessage(message));
}
