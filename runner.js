import { execute } from './execute.js';

self.onmessage = async ({data: {id, program, argument, dispatched}}) => {
  // Translate the page's dispatch timestamp to this worker's time origin.
  const sent = dispatched - performance.timeOrigin;
  try {
    const {code, output, started, runMs} = await execute(program, ['program', argument]);
    self.postMessage({id, code, output, startMs: started - sent, runMs});
  } catch (error) {
    self.postMessage({id, code: -3, output: 'WebAssembly error: ' + error.message,
      startMs: performance.now() - sent, runMs: null});
  }
};
