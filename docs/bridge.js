(async () => {
  const hash = () => location.hash.slice(1);
  const node = document.querySelector('#app');
  if (!window.Elm) {
    node.textContent = 'The editor failed to load. Please reload or use the local SDK.';
    return;
  }
  // Register before exposing an editable document. At most one reload
  // is needed on static hosts without custom response headers.
  if (!window.crossOriginIsolated && navigator.serviceWorker) {
    try {
      const scope = new URL('./', location.href).href;
      if (!navigator.serviceWorker.controller && !sessionStorage.getItem(scope)) {
        await navigator.serviceWorker.register('./isolation.js', {scope});
        await navigator.serviceWorker.ready;
        sessionStorage.setItem(scope, 'isolating');
        location.reload();
        return;
      }
    } catch {
      // The worker reports the isolation requirement in the output panel.
    }
  }
  const app = Elm.Main.init({node, flags: hash()});
  const ports = app.ports;
  // Keep one compiled module in this tab. No arguments, instances or program
  // output are cached. An interrupted runner can be replaced even offline.
  let compiler, runner, cache, pending, timer, wasm;
  function cancel() {
    clearTimeout(timer);
    if (pending?.building) {
      compiler?.terminate();
      compiler = cache = null;
    } else if (pending) {
      runner?.terminate();
      runner = null;
    }
    pending = wasm = null;
  }
  function fail(output) {
    const {id} = pending.job;
    cancel();
    ports.result.send({id, code: -1, output});
  }
  function deadline(loading) {
    clearTimeout(timer);
    timer = loading
      ? setTimeout(() => fail('Rust tools stopped loading. Check the connection and try again.'), 120000)
      : setTimeout(() => fail('Canceled after 30 seconds. Try a shorter program or reload.'), 30000);
  }
  function finish(data) {
    clearTimeout(timer);
    const {id} = pending.job;
    pending = null;
    ports.result.send({...data, id});
  }
  function run(compileMs) {
    pending.building = false;
    const {id, argument} = pending.job;
    const {program, runnerURL, generated} = cache;
    ports.progress.send({id, loaded: 0, total: 0, executing: true});
    try {
      const dispatched = performance.timeOrigin + performance.now();
      const active = runner ?? new Worker(runnerURL);
      runner = active;
      active.onmessage = ({data}) => {
        if (runner !== active || pending?.job.id !== data.id) return;
        if (data.code === 0) wasm = cache.wasm;
        finish({...generated, ...data, compileMs, output: generated.output + data.output});
      };
      active.onerror = event => {
        event.preventDefault();
        if (runner === active && pending?.job.id === id) fail('Cannot start the program worker.');
      };
      active.onmessageerror = () => {
        if (runner === active && pending?.job.id === id) fail('Cannot read the program response.');
      };
      active.postMessage({id, program, argument, dispatched});
    } catch (error) {
      fail(error.message);
    }
  }
  function launch(job) {
    requestAnimationFrame(title);
    if (job.source.length > 32768 || job.argument.length > 1024 || job.argument.includes('\0')) {
      cancel();
      ports.result.send({id: job.id, code: -1, output: 'Use at most 32,768 source characters and 1,024 argument characters. Arguments cannot contain NUL.'});
      return;
    }
    if (pending?.building && pending.job.source === job.source) {
      // Keep the original compilation deadline, but use the latest input.
      pending.job = job;
      return;
    }
    cancel();
    pending = {job, building: false};
    if (cache?.source === job.source) {
      deadline(false);
      run(null);
      return;
    }
    cache = null;
    pending.building = true;
    try {
      const active = compiler ?? new Worker('worker.js', {type: 'module'});
      compiler = active;
      const current = () => compiler === active && pending?.building;
      active.onmessage = ({data}) => {
        if (!current() || data.id !== job.id) return;
        if (data.compiling || data.total) {
          ports.progress.send({id: pending.job.id, loaded: data.loaded || 0, total: data.total || 0, executing: false});
          deadline(!data.compiling);
          return;
        }
        if (!data.program) return finish(data);
        const {id, program, runnerURL, wasm, compileMs, ...generated} = data;
        cache = {source: job.source, program, runnerURL, wasm, generated};
        run(compileMs);
      };
      active.onerror = event => {
        event.preventDefault();
        if (current()) fail('Cannot start the compiler. Reload the page or check that WebAssembly is enabled.');
      };
      active.onmessageerror = () => {
        if (current()) fail('The browser could not read the compiler response.');
      };
      deadline(true);
      active.postMessage({id: job.id, source: job.source});
    } catch (error) {
      fail(error.message);
    }
  }
  ports.submit.subscribe(launch);
  ports.cancel.subscribe(cancel);
  ports.save.subscribe(({name, content}) => {
    const binary = name === 'program.wasm';
    if (binary && !wasm) return;
    const link = document.createElement('a');
    link.href = URL.createObjectURL(new Blob([binary ? wasm : content], {type:binary ? 'application/wasm' : 'text/plain'}));
    link.download = name;
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  });
  const title = () => { const tab = document.querySelector(".samples [aria-current=page]"); if(tab) document.title = tab.textContent + " · Elixir playground · ExNative"; };
  const navigate = () => ports.route.send(hash());
  window.addEventListener('hashchange', navigate);
  window.addEventListener("pagehide", event => {
    if (pending) {
      cancel();
      if(event.persisted) ports.interrupted.send(null);
    }
  });
})();
