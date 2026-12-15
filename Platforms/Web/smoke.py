"""Run in a fresh profile against a local preview or an explicitly supplied player URL."""

import sys
from playwright.sync_api import sync_playwright

with sync_playwright() as pw:
    browser = pw.chromium.launch(
        channel=sys.argv[1] if len(sys.argv) > 1 else "chrome",
        args=["--enable-unsafe-swiftshader"],
    )
    page = browser.new_page(locale="zh-CN")
    page.set_default_timeout(150000)
    errors = []
    page.on("dialog", lambda dialog: dialog.accept())
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.route("https://project-shinkirou.github.io/data/**", lambda route: route.abort())
    page.route(
        "**/shinki_emu_manager_web_bg.wasm",
        lambda route: route.fulfill(status=503),
        times=1,
    )
    page.goto(sys.argv[2] if len(sys.argv)>2 else "http://127.0.0.1:8092/")
    page.wait_for_selector("#retry")
    assert page.locator("#retry").text_content() == "重试"
    with page.expect_navigation(wait_until="domcontentloaded"):
        page.click("#retry")
    page.wait_for_function("typeof window.shinki === 'function'")
    page.wait_for_selector("#splash", state="detached")
    assert (
        page.evaluate(
            "performance.getEntriesByType('resource').filter(e=>e.name.endsWith('.wasm')).length"
        )
        == 1
    )
    page.wait_for_function("document.querySelector('#status').textContent === ''")
    page.evaluate(
        """async () => {
        const {mount,list,state} = await import('./storage.js')
        const {local,latest,install} = await import('./catalog.js')
        const source={id:local,url:local}
        const [entry]=await latest(source)
        const core=await install(source,entry)
        if (entry.abi!=='shinki.emu.native.c.v4')throw Error('wrong ABI')
        const module = await WebAssembly.compile(core.wasm)
        if(!WebAssembly.Module.exports(module).some(e=>e.name==='shinki_emu_query')) throw Error('missing query')
        const url=URL.createObjectURL(new Blob([core.glue],{type:'text/javascript'}))
        const api=await (await import(url)).default({module_or_path:module})
        URL.revokeObjectURL(url)
        const slot=api.__wbindgen_malloc(4,4)
        const memory=new DataView(api.memory.buffer)
        if(api.shinki_emu_query(4,slot)!==0)throw Error('v4 query')
        const table=memory.getUint32(slot,true)
        if(!table||memory.getUint32(table+4,true)!==4)throw Error('v4 table')
        if(api.shinki_emu_query(3,slot)!==1||memory.getUint32(slot,true)!==0)throw Error('unsupported version must return null')
        api.__wbindgen_free(slot,4,4)
        let rejected=false
        try { await install(source,{...entry,sha256:'0'.repeat(64)}) }
        catch (e) {rejected=String(e).includes('SHA-256')}
        if (!rejected) throw Error('digest')
        const handle=await navigator.storage.getDirectory()
        const game={id:crypto.randomUUID(),handle}
        const open=async()=>mount(game,await list(handle))
        const path='UserData/slot.sud'
        let m=await open()
        await m.persist(path,new Uint8Array([42]))
        m=await open()
        if (m.saves[0][1][0]!==42) throw Error('read')
        await m.persist(path,new Uint8Array([44]))
        const saved=await state('backup:'+game.id+':'+path)
        if (new Uint8Array(saved)[0]!==42) throw Error('backup')
        let denied=false
        try {await m.persist('../escape',new Uint8Array())} catch {denied=true}
        if (!denied) throw Error('escape')
        await m.persist(path,null)
        if ((await open()).saves.length) throw Error('delete')
        await m.persist(path,new Uint8Array([19]))
        const outside=await open()
        await outside.persist(path,new Uint8Array([20]))
        let conflict=false
        try {await m.persist(path,new Uint8Array([21]))}
        catch (e) { conflict=String(e).includes('outside Manager') }
        if(!conflict) throw Error('external write')
        const disk=await (await list(handle))[0].file.arrayBuffer()
        if(new Uint8Array(disk)[0]!==20) throw Error('changed external file')
        if((await open()).saves[0][1][0]!==21) throw Error('lost pending bytes')
    }"""
    )
    page.wait_for_function("document.querySelector('#status').textContent === ''")
    page.wait_for_function(
        """async () => {
        const {state}=await import('./storage.js')
        return (await state('sources'))?.some(row=>row.entries?.length)
    }"""
    )
    # Resize the same running Manager. CSS stretching alone must not pass.
    for width, height in [(390, 844), (844, 390), (320, 550), (1280, 720)]:
        page.set_viewport_size({"width": width, "height": height})
        page.wait_for_function(
            """() => {
          const canvas = document.querySelector('#canvas')
          const footer = document.querySelector('#about')
          const scale = devicePixelRatio
          return canvas.clientWidth === innerWidth &&
            canvas.clientHeight + footer.offsetHeight === innerHeight &&
            Math.abs(canvas.width - innerWidth * scale) <= 1 &&
            Math.abs(canvas.height - canvas.clientHeight * scale) <= 1 &&
            document.documentElement.scrollWidth === innerWidth &&
            document.documentElement.scrollHeight === innerHeight
        }"""
        )
    page.wait_for_timeout(3500)
    page.mouse.click(40, 120)
    page.wait_for_timeout(1250)
    page.mouse.click(225, 235)
    page.wait_for_timeout(1250)
    with page.expect_response("**/*-web.zip", timeout=90000):
        page.mouse.click(1198, 113)
    for _ in range(120):
        if page.evaluate("async()=>!!(await (await import('./storage.js')).state('cores-v4'))?.length"):
            break
        page.wait_for_timeout(1000)
    assert page.evaluate(
        "async()=>!!(await (await import('./storage.js')).state('cores-v4'))?.length"
    )
    page.route("**/v2/**", lambda route: route.abort())
    page.reload()
    page.wait_for_selector("#splash", state="detached")
    page.wait_for_function("document.querySelector('#status').textContent === ''")
    assert page.evaluate(
        "async()=>!!(await (await import('./storage.js')).state('cores-v4'))?.length"
    )
    page.evaluate("shinki('uninstall','ethornell-rs')")
    page.wait_for_timeout(500)
    assert page.evaluate(
        "async()=>!(await (await import('./storage.js')).state('cores-v4'))?.length"
    )
    # Exercise a real directory handle without touching any user game.
    page.evaluate(
        """async () => {
        const {state}=await import('./storage.js')
        const root=await (await navigator.storage.getDirectory()).getDirectoryHandle("Games",{create:true})
        for(const path of ["one","one/nested","group/two",".shinki/hidden","a/b/c/d/leaf","a/b/c/d/e/too-deep"]){
            let h=root
            for(const part of path.split("/")) h=await h.getDirectoryHandle(part,{create:true})
            const writer=await (await h.getFileHandle("tilefix.dat",{create:true})).createWritable()
            await writer.write(new Uint8Array([84,73,76,69,1,64,0,48,0,16,96,153]))
            await writer.close()
        }
        window.showDirectoryPicker=async()=>root
        await shinki('add','')
        const games=await state("games")
        const paths=await Promise.all(games.map(async g=>(await root.resolve(g.handle)).join('/')))
        if(paths.sort().join(',')!=='a/b/c/d/leaf,group/two,one')throw Error("wrong game roots")
        await shinki('add','')
        const refreshed=await state("games")
        if(refreshed.length!==3||games.some((g,i)=>g.id!==refreshed[i].id))throw Error("duplicate import")
        const scan=shinki('add','')
        await shinki('cancel-scan','')
        await scan
        if((await state('games')).length!==3)throw Error('cancelled import modified library')
        const {session_change,activate_input,backing_size,sample_pad}=await import('./pkg/shinki_emu_manager_web.js')
        const id=games[0].id
        for(const change of [['override',true],['bind','south','space'],['render','custom',960,540],['field','silent','true']]){
            await shinki('game-edit',JSON.stringify([id,change]))
        }
        let game=(await state('games')).find(g=>g.id===id)
        if(!game.settings.silent||game.work.input_mapping.gamepad.south!=='space')throw Error('missing settings')
        activate_input(JSON.stringify(game))
        if(backing_size(123,456).join()!=='960,540')throw Error('wrong surface')
        if(JSON.parse(sample_pad(1,0,0))[0][0]!=='space'||sample_pad(1,0,0))throw Error('mapping')
        sample_pad(0,0,0)
        const plan=JSON.stringify({plugin:'sample',family:'tilefix'})
        for(const [event,now] of [['started',100],['closed',320],['closed',420]]){
          Object.assign(game,JSON.parse(session_change(JSON.stringify(game),'sample',now,event,plan)))
        }
        if(game.sessions!==1||game.duration!==220||game.history.length!==1)throw Error('session history')
        await shinki('add','')
        game=(await state('games')).find(g=>g.id===id)
        if(!game.settings.silent||game.work.render.width!==960||!game.handle)throw Error('rescan lost settings')
        await shinki('game-edit',JSON.stringify([id,['reset','silent']]))
        if((await state('games')).find(g=>g.id===id).settings.silent!==undefined)throw Error('reset')
    }"""
    )
    assert not errors, errors
    print(
        "Web UI, core download, bad digest, save, reopen, backup, traversal, delete, conflict, cached reopen, uninstall, library imports, settings, gamepad, render and history passed"
    )
    browser.close()
