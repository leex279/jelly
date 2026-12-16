// Run after building Jelly. Requires Python 3.10+, Firefox/Playwright and FFmpeg.
const {firefox} = require("playwright");
const {spawn, execFileSync, execFile} = require("node:child_process");
const {once} = require("node:events");
const {promisify} = require("node:util");
const {mkdtempSync, rmSync, readFileSync} = require("node:fs");
const {tmpdir} = require("node:os");
const {join, resolve} = require("node:path");
const http = require("node:http");
const assert = require("node:assert/strict");

async function test(){
  const home=mkdtempSync(join(tmpdir(),"review-test-"));
  const bin=process.env.JELLY_BIN||resolve("target/release/jelly");
  const python=process.env.PYTHON||"python3";
  const env={...process.env,JELLY_HOME:home,JELLY_URL:"",JELLY_UPDATE_URL:"off",JELLY_BIN:bin};
  const daemon=spawn(bin,["serve","--home",home,"--port","0"],{env,windowsHide:true});
  let media,browser,proxy;
  try{
    const origin=String((await once(daemon.stderr,"data"))[0]).match(/http:\/\/127\.0\.0\.1:\d+/)[0];
    const cli=(...args)=>execFileSync(bin,["--url",origin,...args],{env,windowsHide:true,encoding:"utf8"});
    cli("identity","Thomas");
    cli("identity","Kerstin");
    cli("identity","Thomas");
    const id="youtube:test";
    const clip=join(home,"clip.mp4"), revised=join(home,"clip2.mp4");
    for(const [path,color] of [[clip,"blue"],[revised,"red"]]){
      execFileSync("ffmpeg",["-loglevel","error","-f","lavfi","-i","color="+color+":s=320x180:d=12","-c:v","libx264","-pix_fmt","yuv420p","-movflags","+faststart",path],{windowsHide:true});
    }
    media=spawn(python,["-B","-u","-c",[
      "import jelly_media as m, os",
      "s=m.ThreadingHTTPServer(('127.0.0.1',0),m.Handler)",
      "s.library=m.Library(os.environ['JELLY_HOME'],os.environ['JELLY_URL'])",
      "print(s.server_port)",
      "s.serve_forever()"
    ].join("\n")],{cwd:__dirname,env:{...env,JELLY_URL:origin},windowsHide:true,stdio:["ignore","pipe","inherit"]});
    const files="http://127.0.0.1:"+String((await once(media.stdout,"data"))[0]).trim();
    // Proxy the two services for the CLI. Browser traffic uses the actual
    // Jelly origin for live updates. Static responses emulate the LAN alias.
    proxy=http.createServer((req,res)=>{
      const url=(req.url.startsWith("/files/")?files:origin)+req.url;
      const out=http.request(url,{method:req.method,headers:{...req.headers,host:new URL(url).host}},r=>{
        res.writeHead(r.statusCode,r.headers);r.pipe(res);
      });
      out.on("error",e=>res.destroy(e));
      req.pipe(out);
    });
    proxy.listen(0,"127.0.0.1");
    await once(proxy,"listening");
    const base="http://127.0.0.1:"+proxy.address().port;
    await promisify(execFile)(bin,["--url",base,"identity","Thomas"],{env,windowsHide:true});
    const command=process.env.MEDIA_BIN ? [process.env.MEDIA_BIN] : [python,"-B",join(__dirname,"jelly_media.py")];
    const review=async file=>JSON.parse((await promisify(execFile)(command[0],
      [...command.slice(1),"review",file,"--title","Test render","--jelly",id,"--url",base,"--json"],{env,windowsHide:true})).stdout);
    const first=await review(clip);
    assert.equal(first.link,base+"/j/"+id+"/");
    const state=()=>JSON.parse(cli("state",id));
    assert.equal(state().versions.length,1);
    browser=await firefox.launch({executablePath:process.env.PULSE_FIREFOX});
    const errors=[];
    const pages=[];
    for(const [width,name] of [[1280,"Thomas"],[390,"Kerstin"]]){
      const p=await browser.newPage({viewport:{width,height:820}});
      p.setDefaultTimeout(6000);
      p.on("pageerror",e=>errors.push(e.message));
      await p.route("**/files/**",async route=>{
        const url=new URL(route.request().url());
        await route.fulfill({response:await route.fetch({url:files+url.pathname+url.search})});
      });
      await p.route("**/media/**",route=>{
        const key=new URL(route.request().url()).pathname.split("/").pop();
        assert.match(key,/^[a-f0-9]{64}\.mp4$/);
        return route.fulfill({body:readFileSync(join(home,"objects",key)),contentType:"video/mp4"});
      });
      await p.goto(origin+"/j/"+id+"/");
      await p.selectOption("#person",name);
      await p.waitForFunction(()=>document.querySelector("video").duration===12);
      assert.equal(await p.evaluate(()=>document.documentElement.scrollWidth),width);
      pages.push(p);
    }
    const [desktop,phone]=pages;
    await phone.click("#plus");
    await phone.click('[data-kind="change"]');
    await phone.fill("#text","Cut here");
    await phone.click("#save");
    await desktop.waitForSelector(".note");
    await desktop.click(".note");
    assert.equal(await desktop.locator("video").evaluate(v=>v.currentTime),5);
    assert.equal(state().versions[0].notes[0].by,"person:Kerstin");
    await phone.click('[data-status="approved"]');
    await desktop.waitForSelector("#status:has-text('freigegeben')");
    await desktop.click("#upload");
    await desktop.waitForSelector("#target option:checked",{state:"attached"});
    await desktop.setInputFiles("#file",revised);
    await desktop.click("#submit");
    await desktop.waitForSelector("#done:visible");
    await phone.waitForSelector("#versions option:nth-child(2)",{state:"attached"});
    await review(revised);
    const cuts=state().versions;
    assert.equal(cuts.length,2);
    assert.equal(cuts[0].verdict.status,"approved");
    assert.equal(cuts[1].verdict,null);
    assert.equal(cuts[1].notes.length,0);
    await phone.selectOption("#versions",cuts[1].src);
    assert.equal(await phone.locator(".note").count(),0);
    await phone.selectOption("#versions",cuts[0].src);
    assert.equal(await phone.locator(".note").count(),1);
    assert.deepEqual(errors,[]);
    console.log("Review workflow passed");
  }finally{
    await browser?.close();
    proxy?.close();
    for(const child of [media,daemon])if(child&&child.exitCode===null){
      const closed=once(child,"exit");child.kill();await closed;
    }
    rmSync(home,{force:true,recursive:true});
  }
}
test().catch(error=>{console.error(error);process.exitCode=1});
