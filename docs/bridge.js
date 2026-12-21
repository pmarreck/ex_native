(() => {
  const hash = () => location.hash.slice(1);
  const node = document.querySelector('#app');
  if (!window.Elm) {
    node.textContent = 'The editor failed to load. Please reload or use the local SDK.';
    return;
  }
  const app = Elm.Main.init({node, flags: hash()});
  const ports = app.ports;
  let worker, timer;
  function dispose() {
    if (worker) worker.terminate();
    worker = null;
    clearTimeout(timer);
  }
  function launch(job) {
    requestAnimationFrame(title);
    dispose();
    const fail = output => ports.result.send({id: job.id, code: -1, output});
    try {
      const active = new Worker('worker.js', {type: 'module'});
      worker = active;
      active.onmessage = ({data}) => {
        if (worker !== active) return;
        dispose();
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
  ports.cancel.subscribe(dispose);
  ports.save.subscribe(({name, content}) => {
    const link = document.createElement('a');
    link.href = URL.createObjectURL(new Blob([content], {type:'text/plain'}));
    link.download = name;
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  });
  const title = () => { const tab = document.querySelector(".samples [aria-current=page]"); if(tab) document.title = tab.textContent + " · Elixir playground · ExNative"; };
  const navigate = () => ports.route.send(hash());
  window.addEventListener('hashchange', navigate);
  window.addEventListener("pagehide", event => {
    if(worker) {
      dispose();
      if(event.persisted) ports.interrupted.send(null);
    }
  });
})();
