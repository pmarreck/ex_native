import { WASI, File, OpenFile, ConsoleStdout } from './assets/wasi/index.js';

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

// Every invocation gets fresh memory, descriptors and output decoders.
// Only the compiler receives a source directory and environment variables.
export async function execute(module, args, files, env = []) {
  const out = stream(), err = stream();
  const fds = [new OpenFile(new File([])), out.fd, err.fd];
  if (files) fds.push(files);
  const wasi = new WASI(args, env, fds, {debug: false});
  const instance = await WebAssembly.instantiate(module, {wasi_snapshot_preview1: wasi.wasiImport});
  const started = performance.now();
  let code, diagnostic = '';
  try {
    code = wasi.start(instance);
  } catch (error) {
    code = files ? -1 : 1;
    diagnostic = '\n' + (files ? 'Compiler trap' : 'Runtime error') + ': ' + error.message;
  }
  const output = out.read() + err.read() + diagnostic;
  return {code, output, started, runMs: performance.now() - started};
}
