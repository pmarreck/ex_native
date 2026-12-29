import {memory,fibonacci} from './generated.mjs';
import {observeJobs, measured, liveGreeting, interrupt} from './live.mjs';
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { join, extname } from 'node:path';
import {execFileSync} from 'node:child_process';
import assert from 'node:assert/strict';
const {chromium} = await import(process.env.PW_PATH + '/index.mjs');
const site = process.argv[2];
const remote = site.startsWith('https://');
const files = {'.html':'text/html','.js':'text/javascript','.json':'application/json','.svg':'image/svg+xml','.css':'text/css','.wasm':'application/wasm','.png':'image/png'};
const server = createServer(async (req, res) => {
  try {
    const name = new URL(req.url,'http://localhost').pathname;
    assert(name.startsWith('/ex_native/'));
    const file = name.slice('/ex_native/'.length) || 'index.html';
    res.setHeader('Content-Type',files[extname(file)] || 'text/plain');
    res.end(await readFile(join(site,file)));
  } catch {res.writeHead(404);res.end();}
});
if (!remote) await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const url = remote ? site : 'http://127.0.0.1:'+server.address().port+'/ex_native/';
const browser = await chromium.launch({executablePath:process.env.CHROME});
try {
  const errors = [];
  const page = await browser.newPage({viewport:{width:1366,height:910}});
  await page.addInitScript(observeJobs);
  page.on("response",res=>{if(res.status()>=400) errors.push(res.url()+" "+res.status())});
  page.on('pageerror',err=>errors.push(err.message));
  page.on('console',msg=>{if(msg.type()==='error') errors.push(msg.text())});
  page.setDefaultTimeout(25000);
  const shot = async name => {
    if (process.env.SHOTS) await page.screenshot({path:join(process.env.SHOTS,name+'.png'),fullPage:true});
  };
  const run = async (expected, target = page)=>{
    console.log('Checking',expected.slice(0,45));
    // Elm may still be displaying the previous frame when the runner
    // receives a new job. Both jobs can print exactly the same text.
    await target.waitForFunction(value => {
      if (document.querySelector('[role=alert]')) return true;
      const jobs = window.jobs;
      const panel = document.querySelector('[data-run-id]');
      if (!panel || panel.dataset.runId !== String(jobs.runId) || jobs.checked === jobs.runId) return false;
      if (panel.querySelector('.error')) return true;
      const out = document.querySelector("pre.out");
      if (!out || out.innerText.trim() !== value) return false;
      jobs.checked = jobs.runId;
      return true;
    }, expected);
    const result = target.locator('pre.out');
    if (!await result.count()) throw Error(await target.locator('body').innerText());
    assert.equal((await result.innerText()).trim(),expected);
  };
  const transfers = [];
  page.on('request', request => {
    if (request.url().endsWith('.gz')) transfers.push(request.url());
  });
  const boot = async target => {
    await target.goto(url);
    await target.waitForSelector('progress, .error');
    assert(await target.evaluate(()=>self.crossOriginIsolated));
    await target.waitForSelector('progress',{state:'detached',timeout:120000});
  };
  await boot(page);
  const lock = JSON.parse(await readFile(new URL('../flake.lock', import.meta.url), 'utf8'));
  const revision = lock.nodes[lock.nodes[lock.root].inputs.compiler].locked.rev;
  const counts = JSON.parse(await readFile(new URL('../nix/compiler-count.json', import.meta.url), 'utf8'));
  assert.deepEqual(Object.keys(counts), [revision]);
  assert(Number.isSafeInteger(counts[revision]) && counts[revision] > 0);
  const metadata = JSON.parse(await page.locator('#frontmatter').textContent());
  assert.equal(metadata.revision, revision);
  const sourceLink = page.locator('footer a').first();
  assert.equal(await sourceLink.getAttribute('href'), 'https://github.com/pmarreck/ex_native/tree/' + revision);
  assert.equal(await sourceLink.textContent(), 'ExNative r' + counts[revision] + '-' + revision.slice(0,6));
  await run('Hello, Ada!');
  await shot('desktop');
  await measured(page);
  assert.equal(transfers.length, 2);
  assert.equal(new Set(transfers).size, 2);
  assert.match(await page.locator('.pipeline').innerText(), /Rust → rustc → WebAssembly/);
  await page.reload();
  await run('Hello, Ada!');
  assert.equal(transfers.length, 2, 'Both Rust archives should now be cached');
  const info = page.getByRole('button',{name:'Cost of automatic promotion'});
  const cost = page.getByRole('tooltip');
  await page.getByText('Auto-promote integers to bignums',{exact:true}).hover();
  await cost.waitFor();
  assert.match(await cost.innerText(),/64 bits.*bignums.*966,978-byte Wasm/);
  await shot('cost');
  await page.mouse.move(0,0);
  await cost.waitFor({state:'hidden'});
  await info.focus();
  await cost.waitFor();
  await page.keyboard.press("Tab");
  await cost.waitFor({state:'hidden'});
  await liveGreeting(page,run);
  await page.getByText('Fibonacci',{exact:true}).click();
  await run('144');
  await measured(page);
  await page.fill('#arg','15');
  await run('610');
  await measured(page,'cached');
  const compile = async source => {
    await page.fill('textarea',source);
    await page.locator('.prompt').filter({hasText:'Run to compile'}).waitFor();
    assert.equal(await page.locator('.timings').textContent(),'');
    assert.equal(await page.getByText(/Download .wasm/).count(),0);
    await page.getByRole('button',{name:/Run/}).click();
  };
  const offline = [];
  const record = r=>offline.push(r.url());
  page.context().on('request',record);
  await page.context().setOffline(true);
  const download = async (arg = "7") => {
    const event = page.waitForEvent('download');
    await page.getByText(/Download .wasm/).click();
    const file = await event;
    assert.equal(file.suggestedFilename(),'program.wasm');
    const path = await file.path();
    const bytes = await readFile(path);
    assert(WebAssembly.validate(bytes));
    assert((await page.locator(".status").innerText()).includes(bytes.length+" B"));
    const output = execFileSync(process.env.WASMTIME,['run','-C','cache=n',path,arg],{encoding:'utf8'});
    return {bytes, output, path};
  };
  const fib = await page.locator('textarea').inputValue();
  assert.match(fib,/@max 90/);
  const raised = fib.replace('@max 90','@max 100');
  await page.fill('#arg','100');
  await run('Enter a number from 0 to 90');
  await compile(raised);
  await run('354224848179261915075');
  await shot('hundred');
  const big = await download('93');
  assert.equal(big.output,'12200160415121876738\n');
  assert.equal(big.bytes.length,966978);
  await compile(raised.replace('@max 100','@max 1000'));
  await run('354224848179261915075');
  fibonacci((await download('1000')).path);
  await compile(raised);
  await run('354224848179261915075');
  await page.fill('#arg','92');
  await run('7540113804746346429');
  await measured(page,'cached');
  const small = await download('90');
  assert.deepEqual(small.bytes,big.bytes);
  assert.equal(small.output,'2880067194370816120\n');
  await page.fill('#arg','101');
  await run('Enter a number from 0 to 100');
  await page.fill('#arg','15');
  await run('610');
  await interrupt(page,compile,run);
  await compile('defmodule Try do\n  def main, do: IO.puts("novel")\nend\n');
  await run('novel');
  await page.waitForSelector('.ok');
  await page.getByText('Analysis',{exact:true}).click();
  await page.locator('pre').filter({hasText:'Try.main/0'}).waitFor();
  assert.match(await page.locator('pre').innerText(),/Try.main\/0/);
  await page.getByText('Rust',{exact:true}).click();
  await page.waitForSelector("pre.rust");
  assert.match(await page.locator('pre').innerText(),/fn exn_/);
  assert.equal(await page.locator('a[download]').count(),0);
  const source = 'defmodule Calc do\n  def main, do: IO.inspect(String.to_integer(hd(System.argv()))*3+4)\nend\n';
  await compile(source);
  await run('49');
  const first = await download();
  assert.equal(first.output,'25\n');
  await compile(source.replace('*3','*5'));
  await run('79');
  const second = await download();
  assert.equal(second.output,'39\n');
  assert(!first.bytes.equals(second.bytes));
  await compile(`defmodule Gate do
  def main do
    [s] = System.argv()
    IO.puts(check(String.to_integer(s)))
  end
  defp check(x) when x < 0 when x > 10, do: "outside"
  defp check(_), do: "inside"
end
`);
  await run("outside");
  for (const [arg, answer] of [["0","inside"],["10","inside"],["-1","outside"]]) {
    await page.fill('#arg',arg);
    await run(answer);
  }
  await page.fill('#arg','wrong');
  await page.locator('.error').filter({hasText:/ArgumentError[\s\S]+not a textual representation of an integer/}).waitFor();
  assert.equal(await page.getByText(/Download .wasm/).count(),0);
  await page.fill('#arg','8');
  await run('inside');
  await measured(page,'cached');
  await compile('defmodule Try do\n  def main, do: IO.inspect(%{answer: 42})\nend\n');
  await run('%{answer: 42}');
  assert.equal((await download()).output,'%{answer: 42}\n');
  await measured(page);
  await page.getByText('Rust',{exact:true}).click();
  await page.waitForSelector('pre.rust');
  // Only fixed test sources go to the independent Elixir oracle.
  const oracle = (program,entry,...args) => execFileSync(process.env.ELIXIR,
    ['-e',program + '\n' + entry,'--',...args],{encoding:'utf8',env:{...process.env,ERL_FLAGS:'+S 2'}}).trim();
  const edges = await readFile(new URL('./integers.ex',import.meta.url),'utf8');
  for(const arg of ['9223372036854775807','+9223372036854775808','-9223372036854775810']) {
    await page.fill('#arg',arg);
    await compile(edges);
    await run(oracle(edges,'Edges.main()',arg));
  }
  const divide = 'defmodule Divide do\n  def main, do: IO.inspect(div(10, String.to_integer(hd(System.argv()))))\nend';
  await page.fill('#arg','0');
  await compile(divide);
  await page.locator('.error').filter({hasText:/ArithmeticError.*div\(10, 0\)/}).waitFor();
  assert.doesNotMatch(await page.locator('.error').innerText(),/overflow/);
  await compile(`defmodule Bound do
  def main, do: IO.inspect(square(16, 2))
  defp square(0, x), do: x
  defp square(n, x), do: square(n - 1, x * x)
end`);
  await run(String(2n ** 65536n));
  const loop = 'defmodule Countdown do\n  def main do\n    IO.puts("before")\n    IO.inspect(loop(10000))\n  end\n  defp loop(0), do: :ok\n  defp loop(n), do: loop(n - 1)\nend';
  assert.equal(oracle(loop,'Countdown.main()'),'before\n:ok');
  await compile(loop);
  await run('before\n:ok');
  await compile(loop.replace('10000','100000'));
  await run('before\n:ok');
  await compile(loop.replace('10000','3000').replace('do: loop(n - 1)', 'do: (IO.puts("12345678901234567890123456789012345678901234567890"); loop(n - 1))'));
  await page.locator('.error').filter({hasText:/before[\s\S]+Runtime error: Output exceeds/}).waitFor();
  const recursive = await readFile(new URL('./collection.ex',import.meta.url),'utf8');
  const answer = oracle(recursive,'Collection.main()','12500');
  await page.fill('#arg','12500');
  await compile(recursive);
  await page.locator('.error').filter({hasText:/explicit tail calls|TailCall/i}).waitFor();
  await measured(page,'failed');
  assert.equal(await page.getByText(/Download .wasm/).count(),0);
  await page.getByText('Rust',{exact:true}).click();
  assert.match(await page.locator('pre.rust').innerText(), /become exn_/);
  const self = recursive
    .replace(/  defp right[\s\S]+?(?=  defp sum)/, '')
    .replace('right(n - 1, seed, {item, item})','left(n - 1, seed, {item, item})')
    .replace('[n, n + 1]', '[n, n + 2]');
  assert.equal(oracle(self,'Collection.main()','12500'),answer);
  await compile(self);
  await run(answer);
  const recursiveFile = await download('12500');
  assert.equal(recursiveFile.output,answer+'\n');
  const recursionPeaks = memory(recursiveFile.bytes,[1000,4000,12000,12500,14000].map(n =>
    [n, '{{:s, [0]}, {{{:s, [0]}, [1, 3]}, {{:s, [0]}, [1, 3]}}, '+(n+n*(n+1)/2)+', {:s, [0]}}']));
  assert(Math.max(...recursionPeaks)<=2*1024*1024);
  assert.equal(new Set(recursionPeaks).size,1);
  for(const [name,lengths] of [['retained',[32,768,1024]],['pressure',[512,1024]]]){
    await page.fill('#arg','x'.repeat(1024));
    await compile(await readFile(new URL('./'+name+'.ex',import.meta.url),'utf8'));
    await run('x'.repeat(4096));
    const sample = await download('x');
    const peaks = memory(sample.bytes,lengths.map(n => ['x'.repeat(n),'x'.repeat(n*4)]));
    assert(Math.max(...peaks)<22*1024*1024);
  }
  const formatting = 'defmodule Format do\n  def main do\n    IO.inspect(1.0e20)\n    IO.inspect(1.0e-5)\n    IO.inspect([72,105,10])\n  end\nend';
  const expected = oracle(formatting,'Format.main()');
  assert.equal(expected,'1.0e20\n1.0e-5\n~c"Hi\\n"');
  await compile(formatting);
  await run(expected);
  await compile('defmodule Broken do');
  await page.waitForSelector('.error');
  // Dedicated Rust threads are loaded from one in-memory module.
  const runners = new Set(await page.evaluate(() => window.jobs.runners));
  assert.equal(runners.size,1);
  assert(offline.some(url => runners.has(url)));
  assert.equal(new Set(offline.filter(url => !runners.has(url))).size,1);
  assert(offline.every(url => url.startsWith('blob:' + new URL(page.url()).origin + '/')));
  page.context().off('request',record);
  await page.context().setOffline(false);
  assert.match(await page.locator('.error').innerText(),/error|unexpected/i);
  await page.getByText(/Reset/).click();
  await page.locator(".error").waitFor({state:"detached"});
  await run('144');
  await page.goBack();
  await run('Hello, Ada!');
  await page.goto(url+'#macro');
  await page.reload();
  await run('Elixir!');
  await page.getByText('Unicode & regex',{exact:true}).click();
  await run('true\n1.25');
  const rerun = async arg=>{
    await page.fill('#arg',arg);
  };
  await page.getByText('Streaming π',{exact:true}).click();
  const first200 = '3.14159265358979323846264338327950288419716939937510582097494459230781640628620899862803482534211706798214808651328230664709384460955058223172535940812848111745028410270193852110555964462294895493038196';
  const piSource = await readFile(new URL('../samples/pi.ex',import.meta.url),'utf8');
  const pi = oracle(piSource,'StreamingPi.main()','1000');
  assert.equal(pi.length,1002);
  assert.equal(pi.slice(0,202),first200);
  await run(pi.slice(0,52));
  await measured(page);
  await shot('pi');
  const stream = await download('10');
  assert.equal(stream.output,pi.slice(0,12)+'\n');
  const piPeaks = memory(stream.bytes,[200,500,1000].map(n=>[n,pi.slice(0,n+2)]));
  assert(Math.max(...piPeaks)<=2*1024*1024);
  for(const arg of ['0','1','200','201','1000','1001','-1']){
    await rerun(arg);
    const n = Number(arg);
    await run(n < 0 || n > 1000 ? 'Enter a number from 0 to 1000' : n === 0 ? '3' : pi.slice(0,n+2));
    if (n === 1000) {
      assert.equal((await download(arg)).output,pi+'\n');
      await shot('pi-thousand');
    }
  }
  const resource = await readFile(new URL('./resource.ex',import.meta.url),'utf8');
  for(const arg of ['0','1','2','3','4','5','-1','-3','-6']){
    await page.fill('#arg',arg);
    await compile(resource);
    await run(oracle(resource,'Batch.main()',arg));
  }

  // Keep shared values and captures live across stream callbacks.
  const stateful = await readFile(new URL('./stream-state.ex',import.meta.url),'utf8');
  for (const arg of ['2300','-3']) {
    await page.fill('#arg',arg);
    await compile(stateful);
    await run(oracle(stateful,'StreamState.main()',arg));
  }
  const editor = page.locator('textarea');
  await editor.evaluate(el => { el.scrollTop=el.scrollHeight; });
  assert(await editor.evaluate(el => el.scrollTop>0));
  await page.getByText('Float · 3D',{exact:true}).click();
  // The reference constants are the independently rounded binary64
  // values at 131/100. Derive the vertices without calling host libm.
  const rotation = (c,s)=>{
    const f = x=>Number.isInteger(x)?x.toFixed(1):String(x);
    const lines = ['cos = '+f(c),'sin = '+f(s)];
    for(const z of [-1,1]) for(const [x,y] of [[-1,-1],[1,-1],[1,1],[-1,1]]){
      lines.push('{'+[x*c+z*s,y,z*c-x*s].map(f).join(', ')+'}');
    }
    return lines.join('\n');
  };
  const rotated = rotation(0.25785003253266964,0.966184951612734);
  await run(rotated);
  await measured(page);
  const cube = page.locator('.rotation svg polygon');
  assert.equal(await cube.count(),6);
  const points = await cube.first().getAttribute('points');
  const recording = page.locator('.recording code');
  const comparison = page.locator('.comparison p');
  assert((await comparison.innerText()).includes('ExNative uses core_math_rs to perform transcendental floating point operations and round to the nearest 64-bit float in a way that is deterministic orthogonal to platform, glibc or musl.'));
  const library = comparison.getByRole('link',{name:'core_math_rs',exact:true});
  assert.equal(await library.getAttribute('href'),'https://github.com/pmarreck/core_math_rs/tree/65e949d8ae0eb1af2daa58a16686dded8e15ad89');
  assert.deepEqual(await recording.allTextContents(),['0.2578500325326696','0.25785003253266964']);
  assert.equal(await editor.evaluate(el => el.scrollTop),0);
  await shot('float');
  const standalone = await download('131');
  assert.equal(standalone.output,rotated+'\n');
  await rerun('0');
  await run(rotation(1,0));
  assert.notEqual(await cube.first().getAttribute('points'),points);
  assert.deepEqual(await recording.allTextContents(),['0.2578500325326696','0.25785003253266964']);
  await rerun('131');
  await run(rotated);

  // Verify the linker discards unused trigonometric functions.
  {
    const sizes = {};
    for(const [name,expr,answer] of [
      ['none','x','1.31'],['sine',':math.sin(x)','0.966184951612734'],
      ['cosine',':math.cos(x)','0.25785003253266964'],
      ['both','{:math.cos(x), :math.sin(x)}','{0.25785003253266964, 0.966184951612734}']
    ]){
      await compile('defmodule Angle do\n  def main do\n    x = String.to_integer(hd(System.argv())) / 100\n    IO.inspect('+expr+')\n  end\nend');
      await run(answer);
      assert.equal(await cube.count(),0);
      const file = await download('131');
      assert.equal(file.output,answer+'\n');
      sizes[name] = file.bytes.length;
    }
    for(const single of ['sine','cosine']) assert(sizes.none<sizes[single] && sizes[single]<sizes.both);
    console.log({sizes});
  }
  await page.getByText(/Reset/).click();
  await run(rotated);
  await editor.evaluate(el => { el.scrollTop=el.scrollHeight; });
  assert(await editor.evaluate(el => el.scrollTop>0));
  // Both runs print identical text. Wait for Elm to replace the keyed
  // editor so the old answer cannot satisfy the new run's assertion.
  const previousEditor = await editor.elementHandle();
  await page.getByText(/Reset/).click();
  await page.waitForFunction(previous => !previous.isConnected, previousEditor);
  await previousEditor.dispose();
  await run(rotated);
  assert.equal(await editor.evaluate(el => el.scrollTop),0);
  const checkControls = async () => {
    assert(await page.evaluate(()=>[...document.querySelectorAll("button, a, input, select, textarea")].filter(e=>!e.disabled).every(e=>{const rect=e.getBoundingClientRect();return rect.left>=0 && rect.right<=innerWidth && (!e.matches("button,a") || getComputedStyle(e).cursor==="pointer")})));
  };
  for(const [name,width,height] of [['wide',3440,1440],['laptop',1051,800],['tablet',861,820],['phone',375,812],['small',320,640]]){
    await page.setViewportSize({width,height});
    assert.equal(await page.evaluate(()=>document.body.scrollWidth<=innerWidth),true);
    await checkControls();
    assert(await page.locator('.timings').evaluate(e=>e.scrollWidth<=e.clientWidth && e.scrollHeight<=e.clientHeight));
    await shot('float-'+name);
    await page.getByText('Unicode & regex',{exact:true}).click();
    await run('true\n1.25');
    assert.equal(await page.locator('.comparison').count(),0);
    assert(await page.evaluate(()=>document.body.scrollWidth<=innerWidth));
    await checkControls();
    await shot(name);
    await page.getByText('Float · 3D',{exact:true}).click();
    await run(rotated);
  }
  const quiet = await browser.newPage({javaScriptEnabled:false});
  await quiet.goto(url);
  assert.match(await quiet.locator("body").innerText(),/exn build main.ex/);
  const phone = await browser.newPage({viewport:{width:320,height:740},hasTouch:true,isMobile:true});
  phone.on('pageerror',e=>errors.push(e.message));
  await phone.addInitScript(observeJobs);
  await phone.goto(url+'#fibonacci');
  await phone.waitForSelector('.out');
  await measured(phone);
  await phone.getByRole('button',{name:'Cost of automatic promotion'}).tap();
  await phone.getByRole('tooltip').waitFor();
  assert(await phone.evaluate(()=>document.body.scrollWidth<=innerWidth));
  const go = phone.getByRole('button',{name:/Run/});
  await phone.locator('#arg').fill('11');
  await run('89',phone);
  await measured(phone,'cached');
  await go.tap();
  await run('89',phone);
  await phone.locator('.samples a').first().tap();
  await phone.locator('.out').filter({hasText:'Hello, Ada!'}).waitFor();
  await phone.close();
  if(!remote) {
    const blocked = await browser.newPage();
    await blocked.route('**/assets/exn.wasm',r=>r.abort());
    await blocked.goto(url);
    await blocked.waitForSelector('.error');
    assert.equal(await blocked.locator('.ok').count(),0);
    await blocked.unrouteAll();
    await blocked.getByText(/Reset/).click();
    await blocked.waitForSelector('.out');
    await blocked.close();
    let release;
    const gate = new Promise(resolve=>{release=resolve});
    await page.route('**/assets/exn.wasm',async r=>{await gate; await r.continue()});
    await page.goto(url);
    await page.reload();
    await page.getByRole('button',{name:/Stop/}).click();
    release();
    await page.locator('.prompt').filter({hasText:'Canceled'}).waitFor();
    await page.unrouteAll({behavior:'wait'});
    // Keep the compiler busy until all the edits have been delivered.
    let resume;
    const loading = new Promise(resolve=>{resume=resolve});
    await page.route('**/assets/exn.wasm',async r=>{await loading; await r.continue()});
    const previous = await page.evaluate(()=>window.jobs.builds);
    await page.getByText(/Reset/).click();
    await page.waitForSelector('progress');
    await page.fill('#arg','A');
    await page.fill('#arg','final');
    resume();
    await run('Hello, final!');
    assert.equal(await page.evaluate(()=>window.jobs.builds),previous+1);
    await page.unrouteAll({behavior:'wait'});
    await page.getByText(/Reset/).click();
    await run('Hello, Ada!');
    await page.evaluate(()=>{document.body.style.zoom='200%'});
    await page.getByText(/Reset/).click();
    await run('Hello, Ada!');
  }
  assert.deepEqual(errors,[]);
  console.log('Verified examples, Unicode, offline compilation, standalone downloads with new inputs, compiler, backend and runtime errors, recovery, history and layout.');
}finally{
  await browser.close();
  server.close();
}
