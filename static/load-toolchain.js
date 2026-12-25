// Hashes cover compressed bytes. Cache only complete, validated assets.
// A cache miss, eviction or quota failure never changes compilation.
const asset = path => new URL('./assets/' + path, import.meta.url).href;
async function fetchAsset(path) {
  const response = await fetch(asset(path));
  if (!response.ok) throw Error('Cannot load ' + path + ' (HTTP ' + response.status + ')');
  return response;
}

async function compressed(entry, cache, progress) {
  if (!/^(rustc|libraries)-[0-9a-f]{16}\.gz$/.test(entry.path) ||
      !Number.isSafeInteger(entry.size) || entry.size <= 0 || entry.size > 100000000) {
    throw Error('Invalid Rust toolchain manifest. Reload the page.');
  }
  const url = asset(entry.path);
  const saved = await cache?.match(url).catch(() => null);
  const response = saved || await fetchAsset(entry.path);
  const reader = response.body.getReader();
  const bytes = new Uint8Array(entry.size);
  let offset = 0;
  while (true) {
    const {value, done} = await reader.read();
    if (done) break;
    if (offset + value.length > entry.size) throw Error('Unexpected toolchain size');
    bytes.set(value, offset);
    offset += value.length;
    progress(value.length);
  }
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
  const hex = Array.from(digest, b => b.toString(16).padStart(2, '0')).join('');
  if (offset !== entry.size || hex !== entry.sha256) {
    if (saved) await cache.delete(url).catch(() => {});
    throw Error('Rust toolchain download failed verification. Try again.');
  }
  if (cache && !saved) await cache.put(url, new Response(bytes)).catch(() => {});
  return bytes;
}

function unpack(bytes) {
  return new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip')), {
    headers: {'Content-Type': 'application/wasm'}
  });
}

async function workerScript(path) {
  const response = await fetch(new URL(path, import.meta.url));
  if (!response.ok) throw Error('Could not load ' + path);
  return response.blob();
}

export async function loadToolchain(progress) {
  if (!self.crossOriginIsolated) throw Error('The Rust compiler needs an isolated page. Allow service workers and reload.');
  const manifest = await (await fetchAsset('rustc.json')).json();
  const {rustc, libraries, index} = manifest;
  const total = rustc.size + libraries.size;
  let count = 0, last = -1;
  function advance(n) {
    count += n;
    const percent = Math.floor(count * 100 / total);
    if (percent !== last) progress(count, total);
    last = percent;
  }
  advance(0);
  const cache = await self.caches?.open('exnative-toolchain-v1').catch(() => null);
  const [compiler, library, frontend, thread, runner] = await Promise.all([
    compressed(rustc, cache, advance),
    compressed(libraries, cache, advance),
    fetchAsset('exn.wasm').then(response => WebAssembly.compileStreaming(response)),
    workerScript('rustc-thread.js'), workerScript('runner.js')
  ]);
  const [module, buffer] = await Promise.all([
    WebAssembly.compileStreaming(unpack(compiler)), unpack(library).arrayBuffer()
  ]);
  const groups = new Map(['libs', 'sysroot', 'core'].map(name => [name, new Map()]));
  let offset = 0;
  for (const [group, path, length] of index) {
    const files = groups.get(group);
    if (!files || files.has(path) || !Number.isSafeInteger(length) || length < 0) {
      throw Error('Invalid Rust library index');
    }
    files.set(path, new Uint8Array(buffer, offset, length));
    offset += length;
  }
  if (offset !== buffer.byteLength) throw Error('Incomplete Rust library index');
  if (cache) {
    const keep = [asset(rustc.path), asset(libraries.path)];
    const keys = await cache.keys().catch(() => []);
    for (const key of keys) {
      if (key.url.startsWith(asset('')) && !keep.includes(key.url)) await cache.delete(key).catch(() => {});
    }
  }
  return {module, frontend, workerURL: URL.createObjectURL(thread), runnerURL: URL.createObjectURL(runner), ...Object.fromEntries(groups)};
}
