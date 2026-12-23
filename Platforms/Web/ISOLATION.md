# Threaded Web cores on static hosts

Use the single top-level HTTPS entry at /shinkiemu/manager/stable/ (localhost for development).
Keep isolate.js in that directory. On the first visit the startup shell waits up to five
seconds for activation and retries navigation once before starting Manager. No game,
folder permission request or save can be active in this page at that point. Existing
clients are never claimed and updates wait for old tabs to close.

The worker passes through storage, downloads and network traffic. It adds COOP
same-origin and COEP credentialless on the stable document, and COEP on its own same-origin
worker scripts. It does not cache responses. Use a current desktop Chrome or Edge with COEP credentialless support (Chromium 96+
for the policy itself). Cross-origin no-cors requests such as public poster images
omit cookies and HTTP authentication. Images requiring sign-in may not load.
Explicit CORP restrictions still apply, canvas pixels stay protected, and cross-origin
fetches in CORS mode still require server permission. Same-origin storage and requests
are unaffected. Cross-origin popups cannot depend on window.opener. Browsers that
ignore this policy may lack isolation. Threaded cores must check actual availability.
Check crossOriginIsolated and SharedArrayBuffer in both the page and a dedicated worker.
A core requiring pthreads should declare boolean requiresSharedMemory in web.json
and use the reviewed browser-portable-v1 catalog variant. The Manager checks the flag
at installation and again in the core worker. Ordinary browser packages need no flag.

If service workers are denied or isolation fails, ordinary cores remain available.
For recovery, close other Manager tabs and navigate to the same stable URL with
?isolation=off to load without injected policies and unregister only this worker.
Keep that query for the session. A normal visit enables registration again.
For a site rollback, withdraw threaded catalog rows first, then retire isolate.js
at its original URL with a self-unregistering replacement, allowing existing tabs
to close. Removing the script file alone is insufficient. Preserve site data.
