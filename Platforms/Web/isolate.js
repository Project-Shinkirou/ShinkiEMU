// SPDX-License-Identifier: MPL-2.0
// Public posters often lack CORP. Keep no-cors loads credential-free and opaque.
// Only the stable Manager document and its worker entry points need policies.
// No clients.claim(), skipWaiting(), caches, opaque fetches or header stripping.
const root = new URL(self.registration.scope)
self.addEventListener('fetch', event => {
  const request = event.request
  const url = new URL(request.url)
  if (root.pathname !== '/shinkiemu/manager/stable/' ||
      request.method !== 'GET' || url.origin !== root.origin ||
      !url.pathname.startsWith(root.pathname)) return
  const page = request.mode === 'navigate' && request.destination === 'document'
  if (page) {
    if (![root.pathname, root.pathname + 'index.html'].includes(url.pathname) ||
        url.searchParams.get('isolation') === 'off') return
  } else if (!['worker', 'sharedworker'].includes(request.destination)) return
  event.respondWith((async () => {
    const response = await fetch(request)
    if (response.status !== 200 || response.type !== 'basic' || response.redirected)
      return response
    const headers = new Headers(response.headers)
    if (page) headers.set('Cross-Origin-Opener-Policy', 'same-origin')
    headers.set('Cross-Origin-Embedder-Policy', 'credentialless')
    return new Response(response.body, { status: response.status, headers })
  })())
})
