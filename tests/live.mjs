import assert from 'node:assert/strict';

// Observe the real worker boundary without relying on elapsed time or UI copy.
export function observeJobs() {
  const counts = window.jobs = {builds: 0, runs: 0, stopped: 0, modules: 0, runners: []};
  const programs = new WeakSet();
  const send = Worker.prototype.postMessage;
  const stop = Worker.prototype.terminate;
  window.Worker = class extends Worker {
    constructor(url, ...rest) {
      super(url, ...rest);
      if (String(url).startsWith('blob:')) counts.runners.push(url);
    }
    postMessage(job, ...rest) {
      if (typeof job.source === 'string') {
        counts.builds++;
        counts.runId = job.id;
      }
      if (job.program instanceof WebAssembly.Module) {
        counts.runs++;
        counts.runId = job.id;
        if (!programs.has(job.program)) {
          programs.add(job.program);
          counts.modules++;
        }
      }
      return send.call(this, job, ...rest);
    }
    terminate() {
      counts.stopped++;
      return stop.call(this);
    }
  };
}

export async function measured(page, mode = 'built') {
  const timings = page.locator('.timings span');
  assert.equal(await timings.count(), 3);
  for (const [index, name] of ['Compile', 'Start', 'Run'].entries()) {
    const metric = timings.nth(index);
    assert.equal(await metric.evaluate(e => e.firstChild.textContent), name);
    const value = await metric.locator('strong').textContent();
    if (index === 0 && mode === 'cached') assert.equal(value, 'Cached');
    else if (index > 0 && mode === 'failed') assert.equal(value, 'Skipped');
    else assert.match(value, /^<?[0-9]+(?:\.[0-9])? ms$/);
  }
}

export async function liveGreeting(page, run) {
  const arg = page.locator('#arg');
  await arg.press('End');
  await arg.press('x');
  await run('Hello, Adax!');
  await measured(page, 'cached');
  await arg.press('Backspace');
  await run('Hello, Ada!');
  await arg.press('Control+a');
  await arg.press('Delete');
  await run('Hello, !');
  await arg.fill('雪 & café');
  await run('Hello, 雪 & café!');
  await measured(page, 'cached');
  const {builds, runs, modules} = await page.evaluate(() => window.jobs);
  assert.deepEqual({builds, runs, modules}, {builds: 1, runs: 5, modules: 1});
  const previous = await page.locator('[data-run-id]').getAttribute('data-run-id');
  assert.equal(previous, String(await page.evaluate(() => window.jobs.runId)));
  await arg.press('Control+Enter');
  await page.waitForFunction(() => window.jobs.runs === 6);
  assert.notEqual(previous, String(await page.evaluate(() => window.jobs.runId)));
  await run('Hello, 雪 & café!');
  await measured(page, 'cached');
  assert.equal(await page.evaluate(() => window.jobs.builds), 1);
}

export async function interrupt(page, compile, run) {
  const arg = page.locator('#arg');
  await compile(`defmodule Repeat do
  def main do
    [input] = System.argv()
    if input == "loop", do: repeat(1), else: IO.puts(input)
  end
  defp repeat(0), do: :ok
  defp repeat(n), do: repeat(n)
end`);
  await run('15');
  await measured(page);
  const before = await page.evaluate(() => window.jobs);
  await arg.fill('loop');
  await page.getByText('Running…', {exact: true}).waitFor();
  await arg.fill('latest');
  await run('latest');
  await measured(page, 'cached');
  const after = await page.evaluate(() => window.jobs);
  assert.equal(after.builds, before.builds);
  assert.equal(after.modules, before.modules);
  assert.equal(after.runs, before.runs + 2);
  assert.equal(after.stopped, before.stopped + 1);
  await arg.fill('15');
  await run('15');
}
