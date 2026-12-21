import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { join, extname } from 'node:path';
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
  await page.locator('textarea').fill('defmodule Try do\n  def main, do: IO.puts("novel")\nend\n');
  await page.getByText('Emit Rust',{exact:true}).click();
  await page.waitForSelector('.ok');
  await page.getByText('Analysis',{exact:true}).click();
  await page.locator('pre').filter({hasText:'Try.main/0'}).waitFor();
  assert.match(await page.locator('pre').innerText(),/Try.main\/0/);
  await page.getByText('Rust',{exact:true}).click();
  await page.waitForSelector("pre.rust");
  assert.match(await page.locator('pre').innerText(),/fn exn_/);
  assert.equal(await page.locator('a[download]').count(),0);
  await page.fill('textarea','defmodule Broken do');
  await page.getByText('Emit Rust',{exact:true}).click();
  await page.waitForSelector('.error');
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
    await page.locator('.samples a').first().click();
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
  console.log('Verified examples, Unicode, custom source, diagnostics, recovery, history and layout.');
}finally{
  await browser.close();
  server.close();
}
