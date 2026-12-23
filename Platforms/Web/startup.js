// Paint the branded shell before importing the Manager or opening IndexedDB.
const splash = document.querySelector('#splash')
const phase = document.querySelector('#phase')
const amount = document.querySelector('#amount')
const meter = splash.querySelector('.meter')
const retry = document.querySelector('#retry')
const status = document.querySelector('#status')
const saved = (key) => {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}
const lang = (
  saved('language') === 'system'
    ? navigator.language
    : saved('language') || navigator.language
).split('-')[0]
const messages = {
  zh: [
    '正在下载运行时',
    '正在初始化运行时',
    '正在打开游戏库',
    '启动失败，请检查网络和浏览器设置。',
    '重试',
  ],
  ja: [
    'ランタイムをダウンロード中',
    'ランタイムを初期化中',
    'ライブラリを開いています',
    '起動できません。接続とブラウザーの設定をご確認ください。',
    '再試行',
  ],
  en: [
    'Downloading runtime',
    'Initializing runtime',
    'Opening library',
    'Could not start. Check your connection and browser settings.',
    'Retry',
  ],
}
const copy = messages[lang] || messages.en
document.documentElement.lang =
  lang === 'zh' ? 'zh-CN' : messages[lang] ? lang : 'en'
const theme = saved('theme') || saved('starlight-theme')
splash.toggleAttribute(
  'data-light',
  theme === 'light' ||
    (theme !== 'dark' && matchMedia('(prefers-color-scheme:light)').matches),
)
splash.querySelector('.project').href +=
  (lang === 'zh' ? 'zh-cn' : messages[lang] ? lang : 'en') + '/shinkiemu/'
const size = Number(document.querySelector('script[data-bytes]')?.dataset.bytes)
const frame = () => new Promise((resolve) => requestAnimationFrame(resolve))
export let runtime
async function start() {
  phase.textContent = copy[0]
  const [bindings, response] = await Promise.all([
    import('./pkg/shinki_emu_manager_web.js'),
    fetch(new URL('./pkg/shinki_emu_manager_web_bg.wasm', import.meta.url)),
  ])
  if (!response.ok || !response.body)
    throw Error('WASM HTTP ' + response.status)
  // Count decoded bytes against the built file size, including compressed responses.
  const total =
    size ||
    (!response.headers.has('content-encoding') &&
      Number(response.headers.get('content-length')))
  let received = 0
  const progress = new TransformStream({
    transform(chunk, controller) {
      received += chunk.byteLength
      if (total && received <= total) {
        const percent = Math.floor((100 * received) / total)
        meter.setAttribute('aria-valuenow', percent)
        meter.style.setProperty('--fill', percent + '%')
        amount.textContent = percent + '%'
      } else {
        meter.removeAttribute('aria-valuenow')
        amount.textContent = (received / 1048576).toFixed(1) + ' MiB'
      }
      controller.enqueue(chunk)
    },
    flush() {
      phase.textContent = copy[1]
    },
  })
  const stream = new Response(response.body.pipeThrough(progress), {
    headers: { 'Content-Type': 'application/wasm' },
  })
  const { default: init } = bindings
  // Share compiled code with the probe worker without fetching the app again.
  runtime = WebAssembly.compileStreaming
    ? await WebAssembly.compileStreaming(stream)
    : await WebAssembly.compile(await stream.arrayBuffer())
  await init({ module_or_path: runtime })
  phase.textContent = copy[2]
  amount.textContent = ''
  meter.removeAttribute('aria-valuenow')
  await import('./manager.js')
  await frame()
  await frame()
  status.hidden = false
  splash.classList.add('ready')
  splash.inert = true
  setTimeout(() => splash.remove(), 350)
}
retry.onclick = () => location.reload()
// Run before opening storage or importing Manager. Never reload a live game.
async function bootstrap() {
  const scope = new URL('./', location.href)
  const sw = navigator.serviceWorker
  if (sw && self === top && scope.pathname === '/shinkiemu/manager/stable/' &&
      [scope.pathname, scope.pathname + 'index.html'].includes(location.pathname)) {
    try {
      const script = new URL('isolate.js', scope).href
      const existing = await sw.getRegistration(scope.href)
      const own = existing?.scope === scope.href &&
        [existing.active, existing.waiting, existing.installing].filter(Boolean)
          .every(worker => worker.scriptURL === script)
      if (new URL(location.href).searchParams.get('isolation') === 'off') {
        if (own) await existing.unregister()
        sessionStorage.removeItem('manager-isolation-retry')
      } else if (!existing || own) {
        const first = !crossOriginIsolated && !sw.controller
        const ready = sw.register(script, { scope: scope.href, updateViaCache: 'none' })
          .then(() => sw.ready)
        if (first && sessionStorage.getItem('manager-isolation-retry') !== '1') {
          const registration = await Promise.race([ready, new Promise(resolve => setTimeout(resolve, 5000))])
          if (registration?.active?.scriptURL === script) {
            sessionStorage.setItem('manager-isolation-retry', '1')
            location.reload()
            return
          }
        } else {
          ready.catch(error => console.warn('Manager isolation unavailable', error))
          if (crossOriginIsolated) sessionStorage.removeItem('manager-isolation-retry')
        }
      }
    } catch (error) {
      console.warn('Manager isolation unavailable', error)
    }
  }
  await start()
}
bootstrap().catch((error) => {
  console.error('ShinkiEMU startup', error)
  splash.classList.add('failed')
  phase.textContent = copy[3]
  amount.textContent = ''
  retry.textContent = copy[4]
  retry.hidden = false
})
