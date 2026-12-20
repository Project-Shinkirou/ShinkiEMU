from playwright.sync_api import sync_playwright
from pathlib import Path
import io, zipfile, json, os, sys

web = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()


def local(r):
    name = r.request.url.split("/")[-1]
    if not name:
        return r.fulfill(body="<title>Fixture</title>", content_type="text/html")
    if name == "storage.js":
        return r.fulfill(
            body="const a=[]; export async function state(){return structuredClone(a)} export async function editRows(k,fn){fn(a)}",
            content_type="text/javascript",
        )
    p = (web if name in ["extensions.js", "extension-worker.js"] else root) / name
    return r.fulfill(
        path=str(p),
        content_type="application/wasm" if name.endswith("wasm") else "text/javascript",
    )


z = io.BytesIO()
with zipfile.ZipFile(z, "w") as f:
    f.writestr(
        "extension.json",
        json.dumps(
            dict(
                id="example",
                api=2,
                entry="main.luau",
                provides={"shinki.emu.async_text@1": "translate","action.panel@1":"show"},
            )
        ),
    )
    f.writestr(
        "main.luau",
        "return {show=function() core.open({page='menu'}) end,translate=function(batch) local i=batch.items[1] return {[i.id]='local '..i.text} end}",
    )
with sync_playwright() as p:
    b = p.chromium.launch(channel=os.getenv("PLAYWRIGHT_CHANNEL", "chrome"))
    tab = b.new_page()
    tab.route("**/*", local)
    tab.goto("http://localhost:19931/")
    res = tab.evaluate(
        """async zipped=>{
 const api=await import('./extensions.js'), c=new AbortController()
 await api.launchExtensions(null,[],c.signal)
 const go=()=>api.translateBatch({items:[{id:'18446744073709551615',kind:1,text:'text'}]},async s=>'model '+s.text).then(x=>x?.['18446744073709551615'])
 const first=await go()
 const multi=await api.translateBatch({items:[{id:"1",kind:1,text:"a"},{id:"2",kind:1,text:"b"}]},async s=>Object.fromEntries(s.items.map(row=>[row.id,"translated "+row.text])))
 if(multi["1"]!=="translated a"||multi["2"]!=="translated b") throw Error("multi")
 await api.installExtension('example',new Uint8Array(zipped))
 await api.enableExtension('example',true)
 const same=await go()
 c.abort()
 const next=new AbortController()
 let calls=0
 const game={postMessage:({call},[port])=>{
   if(call.name==='open'&&call.args.page==='menu')calls++
   port.postMessage({value:true})
 }}
 await api.launchExtensions(game,['open'],next.signal)
 if(!(await api.actionNames()).includes('action.panel@1'))throw Error('missing action')
 await api.invokeAction('action.panel@1')
 if(calls!==1)throw Error('wrong number of calls')
 const other=await go()
 await api.enableExtension('example',false)
 await api.invokeAction('action.panel@1')
 if(calls!==1)throw Error('disabled action ran')
 const off=await go()
 next.abort()
 return [first,same,other,off??null]
 }""",
        list(z.getvalue()),
    )
    print(res)
    assert res == ["model text", "model text", "local text", None]
    b.close()
