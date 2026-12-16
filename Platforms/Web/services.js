// Browser crypto, file pickers and HTTP transport only. Rust owns credential
// references, provider requests, limits, presentation and card transactions.
import { state, editRows } from './storage.js'
import {
  lock_vault,
  unlock_vault,
  translate_segment,
  license_text,
  collection,
  message,
} from './pkg/shinki_emu_manager_web.js'
const $ = (id) => document.getElementById(id)
const locale = (
  localStorage.language === 'system'
    ? navigator.language
    : localStorage.language || navigator.language
).split('-')[0]
const t = (zh, en, ja) => (locale === 'zh' ? zh : locale === 'ja' ? ja : en)
const enc = new TextEncoder()
const bytes = (n) => crypto.getRandomValues(new Uint8Array(n))
const keyId = 'credentials-v1'
const aad = enc.encode(location.origin + '/shinkiemu/credentials/v1')
const rounds = 600000
let requests = new AbortController()
let key,
  salt,
  serial,
  opening,
  session = 0
function label() {
  $('vault').textContent = key
    ? t('锁定密钥', 'Lock', 'ロック')
    : t('解锁密钥', 'Unlock', 'ロック解除')
}
function lock() {
  session++
  requests.abort()
  requests = new AbortController()
  turn++
  recent.length = 0
  if ($('locker').open) $('locker').close()
  key = salt = serial = undefined
  lock_vault()
  label()
  $('subtitle').textContent = ''
  $('translated').textContent = ''
  $('segment').value = ''
}
function params(iv) {
  return { name: 'AES-GCM', iv, additionalData: aad, tagLength: 128 }
}
function password(existing) {
  const modal = $('locker'),
    form = $('lock-form')
  const field = $('password'),
    confirm = $('confirm-password')
  form.reset()
  $('lock-title').textContent = existing
    ? t('解锁本地密钥', 'Unlock local credentials', 'ローカルの鍵を解除')
    : t('设置本地密码', 'Create a local password', 'パスワードを設定')
  $('lock-detail').textContent = t(
    '密钥加密保存在本机，刷新后自动锁定。密码遗失无法恢复。解锁前请确认信任本站及已安装的核心。',
    'Credentials are encrypted on this device and lock on reload. Lost passwords cannot be recovered. Only unlock if you trust this site and the installed cores.',
    '端末上で暗号化し、再読込時にロックします。パスワードは復元できません。サイトとコアを信頼できる場合のみ解除してください。',
  )
  $('lock-cancel').textContent = t('取消', 'Cancel', 'キャンセル')
  $('lock-submit').textContent = existing
    ? t('解锁', 'Unlock', '解除')
    : t('创建', 'Create', '作成')
  $('vault-error').textContent = ''
  field.placeholder = t('本地密码', 'Password', 'パスワード')
  field.setAttribute('aria-label', field.placeholder)
  field.autocomplete = existing ? 'current-password' : 'new-password'
  confirm.placeholder = t('再次输入密码', 'Confirm password', 'もう一度入力')
  confirm.setAttribute('aria-label', confirm.placeholder)
  confirm.hidden = !!existing
  confirm.required = !existing
  const epoch = session
  return new Promise((resolve, reject) => {
    modal.onclose = () => {
      form.reset()
      form.onsubmit = null
      reject(t('密钥已锁定', 'Credentials locked', 'ロック中'))
    }
    $('lock-cancel').onclick = () => modal.close()
    form.onsubmit = async (e) => {
      e.preventDefault()
      if (!existing && confirm.value !== field.value) {
        $('vault-error').textContent = t(
          '两次密码不一致',
          'Passwords differ',
          'パスワードが一致しません',
        )
        return
      }
      $('lock-submit').disabled = true
      try {
        const base = await crypto.subtle.importKey(
          'raw',
          enc.encode(field.value),
          'PBKDF2',
          false,
          ['deriveKey'],
        )
        const s = existing?.salt ?? bytes(16)
        const next = await crypto.subtle.deriveKey(
          { name: 'PBKDF2', salt: s, iterations: rounds, hash: 'SHA-256' },
          base,
          { name: 'AES-GCM', length: 256 },
          false,
          ['encrypt', 'decrypt'],
        )
        const data = existing
          ? new TextDecoder().decode(
              await crypto.subtle.decrypt(
                params(existing.iv),
                next,
                existing.cipher,
              ),
            )
          : '{}'
        if (!modal.open || epoch !== session) return
        key = next
        salt = s
        serial = existing?.serial
        if (!existing) await commit(data)
        if (!modal.open || epoch !== session) return
        unlock_vault(data)
        label()
        resolve(data)
        modal.close()
      } catch {
        key = salt = serial = undefined
        field.value = ''
        $('vault-error').textContent = t(
          '解锁或保存失败，请检查密码和站点存储。',
          'Check your password and local storage.',
          'パスワードとサイトデータを確認してください。',
        )
      } finally {
        $('lock-submit').disabled = false
      }
    }
    modal.showModal()
    field.focus()
  })
}
async function commit(data) {
  if (!key) throw 'Vault locked'
  const iv = bytes(12),
    version = crypto.randomUUID(),
    epoch = session
  const cipher = await crypto.subtle.encrypt(params(iv), key, enc.encode(data))
  await editRows(keyId, (rows) => {
    if (epoch !== session || serial !== rows[0]?.serial)
      throw 'Vault changed in another tab'
    rows.splice(0, rows.length, { serial: version, salt, iv, cipher })
  })
  if (epoch === session) serial = version
}
globalThis.shinkiUnlock = () =>
  (opening ??= (async () => {
    const existing = (await state(keyId))?.[0]
    return password(existing)
  })().finally(() => {
    opening = undefined
  }))
globalThis.shinkiCommitVault = commit
$('vault').onclick = () => (key ? lock() : shinkiUnlock().catch(() => {}))
label()
window.addEventListener('pagehide', () => {
  if (key || opening) lock()
})
globalThis.shinkiProduct = () =>
  document.querySelector('meta[name=manager-version]').content
globalThis.shinkiUpdateSettings = () => localStorage.managerUpdate ?? '{}'
globalThis.shinkiUtc = () =>
  new Date().toISOString().slice(0, 16).replace('T', ' ') + ' UTC'
globalThis.shinkiService = async (json) => {
  const { url, headers, body, timeout, limit = 1048576 } = JSON.parse(json)
  let response
  try {
    response = await fetch(url, {
      method: body ? 'POST' : 'GET',
      headers: {
        ...headers,
        ...(body ? { 'Content-Type': 'application/json' } : {}),
      },
      body: body ? JSON.stringify(body) : undefined,
      redirect: 'error',
      credentials: 'omit',
      referrerPolicy: 'no-referrer',
      signal: headers
        ? AbortSignal.any([requests.signal, AbortSignal.timeout(timeout)])
        : AbortSignal.timeout(timeout),
    })
  } catch {
    throw 'Network / CORS'
  }
  if (!response.ok) throw 'HTTP ' + response.status
  const reader = response.body?.getReader()
  if (!reader) return ''
  let size = 0
  const data = []
  for (;;) {
    const { done, value } = await reader.read()
    if (done) break
    if ((size += value.length) > limit) {
      await reader.cancel()
      throw 'Response too large'
    }
    data.push(value)
  }
  return new Blob(data).text()
}
export async function readLicense(path) {
  const response = await fetch(new URL(path, location.href))
  license_text(response.ok ? await response.text() : 'HTTP ' + response.status)
}
export async function syncCollection(game, progress) {
  const subject = game?.metadata?.bangumi
  if (!subject || !game.metadata.vn)
    throw 'SHINKI_EMU_BANGUMI_IDENTITY_REQUIRED'
  await collection(subject, ...progress)
}
export async function showFolder(handle, entries) {
  const names = []
  if (handle) {
    if ((await handle.requestPermission({ mode: 'read' })) !== 'granted')
      throw 'Directory permission required'
    for await (const item of handle.values())
      names.push(item.name + (item.kind === 'directory' ? '/' : ''))
  } else if (entries) {
    const top = new Set()
    for (const { path } of entries.entries) {
      if (!path.startsWith(entries.prefix)) continue
      const name = path.slice(entries.prefix.length)
      top.add(name.includes('/') ? name.split('/')[0] + '/' : name)
    }
    names.push(...top)
  } else throw 'Select the folder again'
  $('files-title').textContent =
    handle?.name ?? t('游戏目录', 'Game folder', 'ゲームフォルダー')
  $('files-list').textContent = names.sort().join('\n')
  $('files').showModal()
}
$('manual').textContent =
  $('translate-go').textContent =
  $('translate-title').textContent =
    t('翻译', 'Translate', '翻訳')
$('translate-info').textContent = t(
  '输入的文本会发往设置中启用的翻译服务商。',
  'This text is sent to your active translation provider.',
  '入力したテキストを選択した翻訳サービスに送信します。',
)
$('translate-close').textContent = t('关闭', 'Close', '閉じる')
$('translate-close').onclick = () => $('translator').close()
$('translate').onclick = $('manual').onclick = () => {
  $('translator').showModal()
  $('segment').focus()
}
$('translate-form').onsubmit = async (e) => {
  e.preventDefault()
  $('translated').textContent = '…'
  try {
    $('translated').textContent = await translate_segment(
      $('segment').value,
      '[]',
      false,
    )
  } catch (err) {
    $('translated').textContent = message(String(err))
  }
}
let turn = 0
const recent = []
export async function subtitle(text) {
  const token = ++turn
  if (!text) {
    recent.length = 0
    $('subtitle').textContent = ''
    return
  }
  if (!key) return
  try {
    const result = await translate_segment(text, JSON.stringify(recent), true)
    recent.push(text)
    if (recent.length > 16) recent.shift()
    if (turn === token) $('subtitle').textContent = result
  } catch {
    if (turn === token) $('subtitle').textContent = ''
  }
}
