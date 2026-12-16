"""Browser-only adapters. Run against a built local preview in a fresh profile.

All game files live in an isolated origin-private filesystem. Network requests
for credentials and metadata are intercepted. No external accounts are used.
"""

import base64
import re
import sys

from playwright.sync_api import sync_playwright

RECIPE = b"""
return {
    id = "public-fixture", version = 1, title = "Test",
    apply = function(ctx)
        ctx.copy("source","tilefix.dat","tilefix.dat")
        ctx.copy("patch","text.bin","base.bin")
        ctx.copy("patch","text.bin","extra.bin")
        local edit=ctx.edit("extra.bin")
        edit:write(0,buffer.fromstring("E"))
        edit:close()
        ctx.copy("source","big.bin","big.bin")
        return {plugin_id="shinki.example.tilefix",configuration={}}
    end
}
"""


def patch_cases(t):
    t.evaluate(
        """async()=>{
      const root=await navigator.storage.getDirectory()
      const game=await root.getDirectoryHandle("fixture",{create:true})
      const patch=await root.getDirectoryHandle("overlay",{create:true})
      const dest=await root.getDirectoryHandle("new",{create:true})
      window.original=game
      window.dest=dest
      async function put(d,n,data){
        const stream=await (await d.getFileHandle(n,{create:true})).createWritable()
        await stream.write(data)
        await stream.close()
      }
      await put(game,"tilefix.dat",new Uint8Array([84,73,76,69,1,64,0,48,0,16,96,153]))
      await put(game,"base.bin","old")
      await put(game,"big.bin",new Uint8Array(5*1024*1024+1).fill(0x7e))
      await put(patch,"text.bin","new")
      const q=[game,patch,dest]
      window.showDirectoryPicker=async()=>q.shift()
      await shinki("add","")
      const {state}=await import("./storage.js")
      window.gameId=(await state("games"))[0].id
      window.runPatch=(op,val="")=>shinki("patch",JSON.stringify([op,val]))
      await runPatch("game",gameId)
      await runPatch("script")
    }"""
    )
    t.locator("#script").set_input_files(
        {"name": "recipe.luau", "mimeType": "text/plain", "buffer": RECIPE}
    )
    t.evaluate(
        """async()=>{
      await runPatch("directory","patch")
      await runPatch("directory","output")
      await runPatch("start")
      const [output]=await Array.fromAsync(dest.values())
      const text=async(d,n)=> (await (await d.getFileHandle(n)).getFile()).text()
      if(await text(output,"base.bin")!=="new"||await text(original,"base.bin")!=="old")
          throw Error("Output must leave the source intact")
      const receipt=JSON.parse(await text(output,"shinki-patch-result.json"))
      if(await text(output,"extra.bin")!=="Eew")throw Error("Copy-on-write edit")
      const big=await (await output.getFileHandle("big.bin")).getFile()
      if(big.size!==5*1024*1024+1 || await big.slice(-1).text()!=="~")throw Error("Large File copy")
      if(receipt.outputs.length!==4) throw Error("Invalid receipt")
      await runPatch("mode","true")
      const {state}=await import("./storage.js")
      const allow=window.confirm
      window.confirm=()=>false
      await runPatch("start")
      window.confirm=allow
      if(await state("patch-backup:"+gameId)||await text(original,"base.bin")!=="old")throw Error("Cancelled approval")
      await state("writes:"+gameId,{"base.bin":{pending:false}})
      await runPatch("start")
      if(await state("patch-backup:"+gameId)||await text(original,"base.bin")!=="old")throw Error("Save protection")
      await state("writes:"+gameId,{})
      const prototype=FileSystemDirectoryHandle.prototype
      const get=prototype.getFileHandle
      let writes=0
      // Stop before creating the second output. No cleanup handler runs on reload.
      prototype.getFileHandle=async function(name,options){
        if(options?.create&&await original.isSameEntry(this)){
          const ref=await state("patch-backup:"+gameId)
          if(!ref?.pending)throw Error("Backup must precede publication")
          if(++writes===2){
            window.interrupted=true
            return new Promise(()=>{})
          }
        }
        return get.call(this,name,options)
      }
      void runPatch("start")
    }"""
    )
    t.wait_for_function("window.interrupted===true", timeout=20000)
    t.reload()
    t.wait_for_selector("#splash", state="detached")
    t.evaluate(
        """async()=>{
      const {state,list}=await import("./storage.js")
      const [game]=await state("games")
      const root=game.handle
      const key="patch-backup:"+game.id
      const ref=await state(key)
      if(!ref?.pending)throw Error("Lost recovery journal")
      const folder=await (await (await root.getDirectoryHandle(".shinki")).getDirectoryHandle("backup")).getDirectoryHandle(ref.run)
      const read=async(d,n)=>(await(await d.getFileHandle(n)).getFile()).text()
      const manifest=JSON.parse(await read(folder,"manifest.json"))
      if(manifest.files.length!==3) throw Error("Missing recovery entries")
      const first=manifest.files[0].path
      const changed=await read(root,first)
      const restore=()=>shinki("patch",JSON.stringify(["restore",""]))
      const put=async data=>{
        const stream=await (await root.getFileHandle(first)).createWritable()
        await stream.write(data)
        await stream.close()
      }
      await shinki("patch",JSON.stringify(["game",game.id]))
      await put("outside")
      await restore()
      if(await read(root,first)!=="outside"||!(await state(key))?.pending)
          throw Error("An external change was overwritten")
      await put(changed)
      await restore()
      if(await state(key)||await read(root,"base.bin")!=="old")throw Error("Recovery failed")
      if((await list(root)).length!==3)throw Error("Created files survived restore or backup leaked")
      if(!JSON.parse(await read(folder,"restored.json")).at)throw Error("Missing recovery marker")
    }"""
    )


def transform_case(t):
    # Synthetic three-byte fixture from the producer's archive decoder tests.
    # No game assets or live credentials enter this worker.
    compressed = base64.b64decode(
        "RFNDIEZPUk1BVCAxLjAwAAAAAAADAAAAAwAAAAAAAAAAWoLmQojNuw+klize8188UCRhv9fv0Rah7nUs"
        "y7toscNLKZb+i+vJ3DkYMtgEJ+7055/LZMNsBHo7Yj7R1Q/CvU/H/fM+6TV17XaNwXTUPDoY4ArW4zMM"
        "CoS3oPNpaavFG3ASedlfd7N4xzXxegGe+m46dIaHv6YqgItMh68O5LRoQM/oleYHbJMkIsBPRIwMocUB"
        "y+ioSbPn9jjn4JblYO9NKpipFlx59aVMhio2fklpm6j8PYVve3ISXWkzlyaiZ7Ac4U2G77NWYaqbQ27r"
        "h3/RY3O/7o5c2PWzZ+CsHlKJgZ0cus848G5wNljShU2fmoIoh6R8HyzRtzI4IGtGSQvXpJ8mia8K9uvm"
        "ExASGmpzw/CQJ8eZxRZx0TQpbRZdp8orw8xLzNim6rMlNK7LvsGvs+V9Znb+XTqJszZJBmgVdCjh4a0H"
        "MjSFlOd28Nd1PFxo4ODyLa5gK1INfJeOQAzqlE+fSNfvWtKDrw9xuGWc4gnYhwM1r9dcJJo18SW/REdn"
        "Zz20tenP7HbXNsnkaJpajCaqMAfYeeT3spjtRLt1oJiA9IgZ90vpZrYjj9RV7dzqIIERGwH+3MKt3iNj"
        "DlgQIfH6XXvxh+FLow9cAANNfxsfRT/oAh5bf+M9LPqPpK34FInKUq867R34McfgTHNcF3suUuizknok"
        "re+ggUA="
    )
    result = t.evaluate(
        """async source=>{
      const {install,latest,local}=await import("./catalog.js")
      const repo={id:local,url:local}
      const entry=(await latest(repo)).find(e=>e.plugin_id==="ethornell-rs")
      const {wasm,glue,spec}=await install(repo,entry)
      if(spec.patchTransform!==1) throw Error("Missing producer extension")
      const script=`return {
        id="abi-fixture",version=1,title="Test",
        apply=function(ctx)
          local buf=ctx.open("source","fixture"):read(0,545)
          local out=ctx.create("result")
          out:write(0,ctx.transform("decode-dsc-v1",buf))
          out:close()
          return {plugin_id="ethornell-rs",configuration={}}
        end
      }`
      const worker=new Worker("patch-worker.js",{type:"module"})
      try{
        return await new Promise((resolve,reject)=>{
          const timer=setTimeout(()=>reject(Error("Patch worker timeout")),15000)
          worker.onerror=e=>reject(Error(e.message))
          worker.onmessage=({data})=>{
            if(data.progress)return
            clearTimeout(timer)
            if(data.error)return reject(Error(data.error))
            resolve(new TextDecoder().decode(data.files.find(row=>row.path==="result").bytes))
          }
          worker.postMessage({
            core:{wasm,glue},
            game:[{path:"fixture",file:new Blob([new Uint8Array(source)])}],
            scripts:[{path:"example.luau",file:new Blob([script])}],
            plan:{entry:"example.luau",releases:[],downloads:[]}
          })
        })
      }finally{worker.terminate()}
    }""",
        list(compressed),
    )
    assert result == "ABA"


def credential_cases(t):
    # Use the real password form and an isolated test secret. Exercise lock,
    # failed unlock, re-open and a mocked private collection write.
    t.locator("#vault").click()
    t.locator("#password").fill("fixture-passphrase")
    t.locator("#confirm-password").fill("fixture-passphrase")
    t.locator("#lock-submit").click()
    t.wait_for_selector("#locker", state="hidden")
    t.evaluate(
        """async()=>{
        await shinkiCommitVault(JSON.stringify({bangumi:"fixture-token"}))
        const {state}=await import("./storage.js")
        const [row]=await state("credentials-v1")
        if(Object.keys(row).sort().join(",")!=="cipher,iv,salt,serial"
          ||new TextDecoder().decode(row.cipher).includes("fixture-token")
          ||JSON.stringify(localStorage).includes("fixture-token"))throw Error("Unexpected vault contents")
    }"""
    )
    t.reload()
    t.wait_for_selector("#splash", state="detached")
    t.locator("#vault").click()
    t.locator("#password").fill("wrong")
    t.locator("#lock-submit").click()
    t.wait_for_function("document.querySelector('#vault-error').textContent.length>0")
    t.locator("#password").fill("fixture-passphrase")
    t.locator("#lock-submit").click()
    t.wait_for_selector("#locker", state="hidden")
    calls = []

    def collect(route):
        calls.append(
            (
                route.request.method,
                route.request.headers.get("authorization") == "Bearer fixture-token",
                route.request.post_data_json,
            )
        )
        route.fulfill(status=204, headers={"Access-Control-Allow-Origin": "*"})

    t.route("https://api.bgm.tv/v0/users/-/collections/17", collect)
    t.evaluate(
        """async()=>{await (await import("./pkg/shinki_emu_manager_web.js")).collection(17,"wish",6,"test")}"""
    )
    assert calls == [
        ("POST", True, {"type": 1, "private": True, "rate": 6, "comment": "test"})
    ]
    t.locator("#vault").click()
    assert t.inner_text("#vault") == "解锁密钥"


if __name__ == "__main__":
    with sync_playwright() as pw:
        browser = pw.chromium.launch(
            channel=sys.argv[1] if len(sys.argv) > 1 else "chrome",
            args=["--enable-unsafe-swiftshader"],
        )
        page = browser.new_page(locale="zh-CN", viewport={"width": 1280, "height": 800})
        errors = []
        page.on("dialog", lambda dialog: dialog.accept())
        page.on("pageerror", lambda error: errors.append(str(error)))
        url = sys.argv[2] if len(sys.argv) > 2 else "http://127.0.0.1:8092/"
        page.route(
            re.compile("^https://"),
            lambda route: (
                route.continue_()
                if route.request.url.startswith(url)
                else route.abort()
            ),
        )
        page.goto(url)
        page.wait_for_selector("#splash", state="detached")
        transform_case(page)
        patch_cases(page)
        credential_cases(page)
        assert not errors, errors
        browser.close()
        print(
            "CoreKit patch transform, patch copy, interrupted write, conflict, restore, encrypted credentials and mocked collection passed"
        )
