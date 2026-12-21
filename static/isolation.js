// GitHub Pages cannot configure these headers. Restrict isolation to
// same-origin documents and workers within the playground's scope.
self.addEventListener('install', event => event.waitUntil(self.skipWaiting()));
self.addEventListener('activate', event => event.waitUntil(self.clients.claim()));
self.addEventListener('fetch', event => {
  const request = event.request;
  if (!request.url.startsWith(self.registration.scope) ||
      !['document', 'worker', 'sharedworker'].includes(request.destination)) return;
  event.respondWith((async () => {
    const result = await fetch(request);
    if (!result.ok || result.redirected || result.type !== 'basic') return result;
    const headers = new Headers(result.headers);
    headers.set('Cross-Origin-Opener-Policy', 'same-origin');
    headers.set('Cross-Origin-Embedder-Policy', 'require-corp');
    return new Response(result.body, {status: result.status, statusText: result.statusText, headers});
  })());
});
