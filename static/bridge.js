(() => {
  const hash = () => location.hash.slice(1);
  const node = document.querySelector('#app');
  if (!window.Elm) {
    node.textContent = 'The editor failed to load. Please reload or use the local SDK.';
    return;
  }
  const app = Elm.Main.init({node, flags: hash()});
  const ports = app.ports;
  let worker, timer, wasm;
  function dispose() {
    if (worker) worker.terminate();
    clearTimeout(timer);
    worker = timer = wasm = null;
  }
  function launch(job) {
    requestAnimationFrame(title);
    if (timer) dispose();
    wasm = null;
    const fail = output => ports.result.send({id: job.id, code: -1, output});
    try {
      const active = worker ?? new Worker('worker.js', {type: 'module'});
      worker = active;
      active.onmessage = ({data}) => {
        if (worker !== active) return;
        clearTimeout(timer);
        timer = null;
        wasm = data.wasm;
        delete data.wasm;
        ports.result.send(data);
      };
      const abort = message => {
        if (worker !== active) return;
        dispose();
        fail(message);
      };
      active.onerror = event => {
        event.preventDefault();
        abort('Cannot start the compiler. Reload the page or check that WebAssembly is enabled.');
      };
      active.onmessageerror = () => abort('The browser could not read the compiler response.');
      timer = setTimeout(() => abort('Canceled after 30 seconds. Try a shorter program or reload.'), 30000);
      active.postMessage(job);
    } catch (error) {
      dispose();
      fail(error.message);
    }
  }
  ports.submit.subscribe(launch);
  ports.cancel.subscribe(() => {
    wasm = null;
    if (timer) dispose();
  });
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
    if(timer) {
      dispose();
      if(event.persisted) ports.interrupted.send(null);
    }
  });
})();
