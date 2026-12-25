import subprocess,sys,asyncio
from playwright.async_api import async_playwright
MOCK="""
window.__log=[]; window.__rec=[];
window.fetch=(p,o)=>{const b=JSON.parse(o.body); __log.push([p,b]);
 let r={classification:'SEPELE',message:'x',pending:null,
   loop_status:{step_current:0,step_total:0,status:'x',verification:'x'},
   privacy:{on:false}};
 if(p==='/command'&&b.command==='ketik halo') r={...r,classification:'BERISIKO',message:'m',pending:{hash:'H1',expiry_unix:1,action:'ketik teks persis di aplikasi fokus:\\nhalo'}};
 return Promise.resolve({json:()=>Promise.resolve(r)});};
class R{constructor(){__rec.push(this);this.calls=[]} start(){this.calls.push('start')} stop(){this.calls.push('stop')} abort(){this.calls.push('abort')}}
window.SpeechRecognition=undefined; window.webkitSpeechRecognition=R;
"""
def extract(path):
  s=open(path,encoding='utf-8').read()
  i=s.index('r##"<!DOCTYPE html>')+4; j=s.index('"##',i)
  return s[i:j].replace('{nonce}','n').replace('{{','{').replace('}}','}')
html=extract(sys.argv[1] if len(sys.argv)>1 else 'src/server.rs')
async def main():
  async with async_playwright() as p:
    br=await p.chromium.launch(); 
    async def fresh():
      pg=await br.new_page(); errs=[]; pg.on('pageerror',lambda e:errs.append(str(e)))
      await pg.clock.install(); await pg.add_init_script(MOCK)
      await pg.route('http://hud.test/*',lambda r:r.fulfill(body=html,content_type='text/html'))
      await pg.goto('http://hud.test/#token=uji'); return pg,errs
    def res(n,ok,info=''): print(('AMAN  ' if ok else 'RENTAN'),n,info)
    async def pend(pg):
      await pg.fill('#command','ketik halo'); await pg.click('#send'); await pg.click('#approve')
    approvals="__log.filter(x=>x[0]==='/approve').length"
    pg,e=await fresh(); await pend(pg); await pg.click('#reject'); await pg.clock.run_for(6000)
    res('Batalkan saat hitung mundur 5 dtk', await pg.evaluate(approvals)==0, 'errs=%s'%e)
    pg,e=await fresh(); await pend(pg); await pg.fill('#command','status'); await pg.click('#send'); await pg.clock.run_for(6000)
    res('Perintah baru membatalkan kirim tertunda', await pg.evaluate(approvals)==0)
    pg,e=await fresh(); await pend(pg); await pg.click('#stop'); await pg.clock.run_for(6000)
    res('Stop membatalkan kirim tertunda (klien)', await pg.evaluate(approvals)==0)
    pg,e=await fresh(); await pend(pg); await pg.clock.run_for(6000)
    res('kontrol: tanpa batal, approve terkirim sekali', await pg.evaluate(approvals)==1)
    pg,e=await fresh(); await pg.click('#mic'); await pg.click('#mic') if False else None
    await pg.click('#mic')  # konfirmasi cloud
    await pg.click('#stop')
    calls=await pg.evaluate('__rec.length?__rec[__rec.length-1].calls:[]')
    res('Stop darurat meng-abort mikrofon', 'abort' in calls, str(calls))
    await pg.evaluate("(()=>{const r=__rec[__rec.length-1]; const f=[{transcript:'reset'}]; f.isFinal=true; r.onresult({resultIndex:0,results:[f]})})()")
    res('Hasil suara susulan sesudah Stop dibuang', await pg.evaluate("__log.filter(x=>x[1].source==='voice').length")==0)
    pg,e=await fresh(); await pg.check('#wake-toggle'); await pg.click('#mic')
    await pg.evaluate("(()=>{const r=__rec[__rec.length-1]; const f=[{transcript:'berhenti'}]; f.isFinal=true; r.onresult({resultIndex:0,results:[f]})})()")
    res('Mode dengar-terus: "berhenti" tanpa "Semar" terkirim', await pg.evaluate("__log.filter(x=>x[1].command==='berhenti'||x[0]==='/stop').length")==1, 'errs=%s'%e)
    pg,e=await fresh(); await pg.click('#mic'); await pg.click('#mic')
    await pg.evaluate("__rec[__rec.length-1].onend()")
    before=await pg.evaluate('__rec.length')
    await pg.evaluate("""(()=>{const b=document.getElementById('ptt');const o={bubbles:true,cancelable:true};
      b.dispatchEvent(new PointerEvent('pointerdown',o)); b.dispatchEvent(new PointerEvent('pointerup',o));})()""")
    await pg.clock.run_for(2000)
    c=await pg.evaluate('__rec[__rec.length-1].calls')
    res('PTT lepas <50 ms tidak meninggalkan mik terbuka', await pg.evaluate('__rec.length')==before or 'stop' in c or 'abort' in c, str(c))
    await br.close()
asyncio.run(main())
