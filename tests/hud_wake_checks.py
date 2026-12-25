#!/usr/bin/env python3
"""Regresi HUD panggilan suara. JavaScript diambil persis dari src/server.rs, dijalankan di
Chromium; mikrofon, pengenal suara, dan server dipalsukan. Pakai: python3 tests/hud_wake_checks.py [server.rs]
AMAN = ditahan, RENTAN = tembus."""
import sys, asyncio
from playwright.async_api import async_playwright

MOCK = """
window.__log=[]; window.__rec=[]; window.__voice='bos'; window.__tracks=[]; window.__gum='now';
window.fetch=(p,o)=>{__log.push([p,JSON.parse(o.body)]);
  return Promise.resolve({json:()=>Promise.resolve({classification:'SEPELE',message:'x',pending:null,
    loop_status:{step_current:0,step_total:0,status:'x',verification:'x'},
    privacy:{on:false}})});};
class R{start(){} stop(){} abort(){} constructor(){__rec.push(this)}}
window.SpeechRecognition=undefined; window.webkitSpeechRecognition=R;
const stream=()=>{const t={live:true,stop(){this.live=false}}; __tracks.push(t); return {getTracks:()=>[t]};};
Object.defineProperty(navigator,'mediaDevices',{value:{getUserMedia:()=> __gum==='now'
  ? Promise.resolve(stream()) : new Promise(r=>{window.__grant=()=>r(stream())})}});
window.AudioContext=class{ constructor(){this.sampleRate=48000}
  createMediaStreamSource(){return {connect(){}}}
  createAnalyser(){return {fftSize:2048,frequencyBinCount:1024,getFloatFrequencyData(a){
    for(let i=0;i<a.length;i++){const low=i<40; a[i]= __voice==='bos' ? (low?-20:-70) : (low?-70:-20);}}}}
  close(){return Promise.resolve()} };
"""

def html(path):
    s = open(path, encoding="utf-8").read()
    i = s.index('r##"<!DOCTYPE html>') + 4
    j = s.index('"##', i)
    return s[i:j].replace("{nonce}", "n").replace("{{", "{").replace("}}", "}")

SAY = """t=>{const r=__rec[__rec.length-1]; const f=[{transcript:t}]; f.isFinal=true;
  r.onresult({resultIndex:0,results:[f]})}"""
bad = 0

def res(name, ok, info=""):
    global bad
    bad += not ok
    print("AMAN  " if ok else "RENTAN", name, info)

async def main():
    page_src = html(sys.argv[1] if len(sys.argv) > 1 else "src/server.rs")
    async with async_playwright() as p:
        br = await p.chromium.launch()

        async def fresh(wake=False, mic=True):
            pg = await br.new_page()
            errs = []
            pg.on("pageerror", lambda e: errs.append(str(e)))
            await pg.clock.install()
            await pg.add_init_script(MOCK)
            await pg.route("http://hud.test/*", lambda r: r.fulfill(body=page_src, content_type="text/html"))
            await pg.goto("http://hud.test/#token=uji")
            if wake:
                await pg.check("#wake-toggle")
                await pg.click("#mic")  # konfirmasi mode cloud
            elif mic:
                await pg.click("#mic")
                await pg.click("#mic")
            await pg.clock.run_for(100)
            return pg, errs

        sent = "__log.filter(x=>x[1].source==='voice').map(x=>x[1])"

        pg, _ = await fresh(wake=True)
        t = await pg.title()
        res("H1 judul HUD saat mendengar tetap diawali SEMAR (penjaga keyboard/klik)",
            t.lower().startswith("semar"), repr(t))

        pg, _ = await fresh(wake=True)
        await pg.clock.run_for(6000)                      # Bos mengobrol, tanpa memanggil
        await pg.evaluate(SAY, "nanti sore kita rapat")   # diabaikan HUD
        await pg.evaluate("__voice='asing'")
        await pg.clock.run_for(1000)                      # orang lain memerintah
        await pg.evaluate(SAY, "Semar, buat file x.txt isi")
        f = (await pg.evaluate(sent))[-1].get("features")
        leak = f is not None and f[2] > f[13]             # pita rendah = suara Bos
        res("H2 ciri suara orang lain tidak tercampur sisa suara Bos", not leak,
            "rendah=%.2f tinggi=%.2f" % (f[2], f[13]) if f else "tanpa ciri")

        pg, _ = await fresh(mic=False)
        await pg.evaluate("__gum='later'")
        await pg.click("#mic"); await pg.click("#mic")
        await pg.click("#stop")
        await pg.evaluate("__grant()")
        await pg.clock.run_for(200)
        live = await pg.evaluate("__tracks.filter(t=>t.live).length")
        res("H3 izin mikrofon terlambat sesudah Stop tidak membuka mik", live == 0, "track hidup=%d" % live)

        pg, _ = await fresh()
        await pg.evaluate(SAY, "status")
        await pg.evaluate("__rec[__rec.length-1].onend()")
        await pg.clock.run_for(200)
        live = await pg.evaluate("__tracks.filter(t=>t.live).length")
        res("H4 mik tertutup sesudah satu perintah selesai", live == 0, "track hidup=%d" % live)

        pg, _ = await fresh()
        await pg.click("#enroll")
        await pg.clock.run_for(500)
        await pg.evaluate(SAY, "berhenti")
        cmds = [c["command"] for c in await pg.evaluate(sent)]
        res("H5 'berhenti' saat pendaftaran suara tetap terkirim", "berhenti" in cmds, str(cmds))

        for phrase in ["eh berhenti", "please stop", "sudah berhenti"]:
            pg, _ = await fresh(wake=True)
            await pg.evaluate(SAY, phrase)
            res("H6 wake: %r terkirim" % phrase, len(await pg.evaluate(sent)) == 1)

        pg, _ = await fresh(wake=True)
        await pg.evaluate("speaking=true")
        await pg.evaluate(SAY, "berhenti")
        res("H7 'berhenti' yang tiba saat SEMAR bicara tidak dibuang", len(await pg.evaluate(sent)) == 1)

        pg, errs = await fresh()
        await pg.clock.run_for(500)
        await pg.evaluate(SAY, "status")
        got = await pg.evaluate(sent)
        res("kontrol: suara Bos biasa terkirim dengan ciri", bool(got) and bool(got[-1].get("features")) and not errs, str(errs))
        await br.close()
    print("RENTAN:", bad)
    sys.exit(1 if bad else 0)

asyncio.run(main())
