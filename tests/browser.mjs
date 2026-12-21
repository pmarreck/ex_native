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
  page.on("response",res=>{if(res.status()>=400) errors.push(res.url()+" "+res.status())});
  page.on('pageerror',err=>errors.push(err.message));
  page.on('console',msg=>{if(msg.type()==='error') errors.push(msg.text())});
  page.setDefaultTimeout(25000);
  const result = page.locator('pre.out');
  const shot = async name => {
    if (process.env.SHOTS) await page.screenshot({path:join(process.env.SHOTS,name+'.png'),fullPage:true});
  };
  const run = async expected=>{
    await page.waitForFunction(value => document.querySelector("pre.out")?.innerText.trim() === value || document.querySelector(".error, [role=alert]"), expected);
    if (!await result.count()) throw Error(await page.locator('body').innerText());
    assert.equal((await result.innerText()).trim(),expected);
  };
  await page.goto(url);
  await run('Hello, Ada!');
  await shot('desktop');
  await page.fill('#arg','雪 & café');
  await page.keyboard.press('Control+Enter');
  await run('Hello, 雪 & café!');
  await page.getByText('Fibonacci',{exact:true}).click();
  await run('144');
  await page.fill('#arg','15');
  await page.getByRole('button',{name:/Run/}).click();
  await run('610');
  const compile = async source => {
    await page.fill('textarea',source);
    assert.equal(await page.getByText(/Download .wasm/).count(),0);
    await page.getByRole('button',{name:/Run/}).click();
  };
  const offline = [];
  const record = r=>offline.push(r.url());
  page.context().on('request',record);
  await page.context().setOffline(true);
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
  const download = async () => {
    const event = page.waitForEvent('download');
    await page.getByText(/Download .wasm/).click();
    const file = await event;
    assert.equal(file.suggestedFilename(),'program.wasm');
    const path = await file.path();
    const bytes = await readFile(path);
    assert(WebAssembly.validate(bytes));
    const output = execFileSync(process.env.WASMTIME,['run','-C','cache=n',path,'7'],{encoding:'utf8'});
    return {bytes, output};
  };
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
    await page.keyboard.press('Control+Enter');
    await run(answer);
  }
  await page.fill('#arg','wrong');
  await page.keyboard.press('Control+Enter');
  await page.locator('.error').filter({hasText:'Runtime error'}).waitFor();
  assert.equal(await page.getByText(/Download .wasm/).count(),0);
  await compile('defmodule Try do\n  def main, do: IO.inspect(%{answer: 42})\nend\n');
  await page.locator('.error').filter({hasText:/Wasm generation failed.*Line 2:.*Map/s}).waitFor();
  assert.equal(await page.locator('.ok').count(),0);
  await page.getByText('Rust',{exact:true}).click();
  await page.waitForSelector('pre.rust');
  // Only fixed test sources go to the independent Elixir oracle.
  const oracle = (program,entry) => execFileSync(process.env.ELIXIR,
    ['-e',program + '\n' + entry],{encoding:'utf8',env:{...process.env,ERL_FLAGS:'+S 2'}}).trim();
  const loop = 'defmodule Countdown do\n  def main do\n    IO.puts("before")\n    IO.inspect(loop(10000))\n  end\n  defp loop(0), do: :ok\n  defp loop(n), do: loop(n - 1)\nend';
  assert.equal(oracle(loop,'Countdown.main()'),'before\n:ok');
  await compile(loop);
  await run('before\n:ok');
  await compile(loop.replace('10000','100000'));
  await page.locator('.error').filter({hasText:/before\s+Runtime error: .*limit/}).waitFor();
  await compile(loop.replace('10000','3000').replace('do: loop(n - 1)', 'do: (IO.puts("12345678901234567890123456789012345678901234567890"); loop(n - 1))'));
  await page.locator('.error').filter({hasText:/before[\s\S]+Runtime error: Output exceeds/}).waitFor();
  const formatting = 'defmodule Format do\n  def main do\n    IO.inspect(1.0e20)\n    IO.inspect(1.0e-5)\n    IO.inspect([72,105,10])\n  end\nend';
  const expected = oracle(formatting,'Format.main()');
  assert.equal(expected,'1.0e20\n1.0e-5\n~c"Hi\\n"');
  await compile(formatting);
  await run(expected);
  await compile('defmodule Broken do');
  await page.waitForSelector('.error');
  assert.deepEqual(offline,[]);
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
  for(const [name,width,height] of [['wide',3440,1440],['phone',375,812],['small',320,640]]){
    await page.setViewportSize({width,height});
    assert.equal(await page.evaluate(()=>document.body.scrollWidth<=innerWidth),true);
    assert(await page.evaluate(()=>[...document.querySelectorAll("button, a, input, textarea")].filter(e=>!e.disabled).every(e=>{const rect=e.getBoundingClientRect();return rect.left>=0 && rect.right<=innerWidth && (!e.matches("button,a") || getComputedStyle(e).cursor==="pointer")})));
    await shot(name);
  }
  const quiet = await browser.newPage({javaScriptEnabled:false});
  await quiet.goto(url);
  assert.match(await quiet.locator("body").innerText(),/exn build main.ex/);
  const phone = await browser.newPage({viewport:{width:320,height:740},hasTouch:true,isMobile:true});
  phone.on('pageerror',e=>errors.push(e.message));
  await phone.goto(url+'#fibonacci');
  await phone.waitForSelector('.out');
  const go = phone.getByRole('button',{name:/Run/});
  await phone.locator('#arg').fill('11');
  await go.tap();
  await phone.locator('.out').filter({hasText:'89'}).waitFor();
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
    await page.getByText(/Reset/).click();
    await run('Hello, Ada!');
    await page.evaluate(()=>{document.body.style.zoom='200%'});
    await page.getByText(/Reset/).click();
    await page.waitForSelector('.out');
  }
  assert.deepEqual(errors,[]);
  console.log('Verified examples, Unicode, offline compilation, standalone downloads with new inputs, compiler, backend and runtime errors, recovery, history and layout.');
}finally{
  await browser.close();
  server.close();
}
