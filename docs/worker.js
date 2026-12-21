import { WASI, File, OpenFile, PreopenDirectory, ConsoleStdout } from './assets/wasi/index.js';

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const limit = 8 * 1024 * 1024;

async function resource(name) {
  const response = await fetch('./assets/' + name);
  if (!response.ok) throw Error('Could not load ' + name + ' (HTTP ' + response.status + ').');
  return response;
}

function stream() {
  const decode = new TextDecoder();
  let text = '';
  const fd = new ConsoleStdout(bytes => {
    text += decode.decode(bytes, {stream: true});
    if (text.length > 131072) throw Error('Output exceeds the playground limit.');
  });
  return {fd, read: () => text + decode.decode()};
}

async function execute(binary, args, files) {
  const out = stream(), err = stream();
  const fds = [new OpenFile(new File([])), out.fd, err.fd];
  if (files) fds.push(files);
  const wasi = new WASI(args, [], fds, {debug: false});
  const bytes = await (await resource(binary)).arrayBuffer();
  const {instance} = await WebAssembly.instantiate(bytes, {wasi_snapshot_preview1: wasi.wasiImport});
  const code = wasi.start(instance);
  return {code, output: out.read() + err.read()};
}

async function build({source, sample, argument}) {
  if (source.length > 32768 || argument.length > 1024 || argument.includes('\0')) {
    throw Error('Use at most 32,768 source characters and 1,024 argument characters. Arguments cannot contain NUL.');
  }
  const root = new PreopenDirectory('.', new Map([['main.ex', new File(encoder.encode(source))]]));
  const compilation = await execute('exn.wasm', ['exn', 'emit-rust', 'main.ex', '--native', '--out-dir', 'rust'], root);
  if (compilation.code) return compilation;
  const files = root.dir.contents.get('rust').contents;
  const main = files.get('src').contents.get('main.rs').data;
  const report = files.get('reachability.json').data;
  if (main.length + report.length > limit) throw Error('Generated files exceed 8 MiB. Try a smaller example.');
  const generated = {rust: decoder.decode(main), report: decoder.decode(report)};
  if (!sample) return {...compilation, ...generated, ran: false};
  if (!/^[a-z]+$/.test(sample)) throw Error('Unknown sample name.');
  const hash = await crypto.subtle.digest('SHA-256', main);
  const actual = Array.from(new Uint8Array(hash), n => n.toString(16).padStart(2, '0')).join('');
  const expected = await (await resource(sample + '.sha256')).text();
  if (actual !== expected.trim()) throw Error('The example and compiler versions differ. Reload to get matching files.');
  const execution = await execute(sample + '.wasm', [sample, argument]);
  return {...execution, ...generated, ran: true, output: compilation.output + execution.output};
}

self.onmessage = async ({data}) => {
  try {
    self.postMessage({id: data.id, ...await build(data)});
  } catch (error) {
    self.postMessage({id: data.id, code: -1, output: error.message || String(error)});
  }
};
