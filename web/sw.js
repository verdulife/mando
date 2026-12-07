// Service worker de la webapp.
//
// Regla que no se puede romper: las rutas `/api/` van siempre a la red y nunca
// entran en la caché. El panel de administración pide `/api/status` cada vez que
// abre el diálogo de conectar un dispositivo, así que una respuesta cacheada le
// daría una dirección vieja, que es justo lo que pasaba con la revisión anterior
// de este archivo.
//
// `CACHE_NAME` es la palanca de versión: al subirla, `activate` borra las cachés
// anteriores y los clientes recogen el frontend nuevo. Súbela siempre que cambien
// `index.html`, `styles.css` o los componentes.
const CACHE_NAME = 'mando-v33';
const PRECACHE_ASSETS = [
  '/',
  '/index.html',
  '/manifest.json',
  '/icons/icon-192.png',
  '/icons/icon-512.png',
  '/icons/apple-touch-icon.png'
];

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches.open(CACHE_NAME).then((cache) => cache.addAll(PRECACHE_ASSETS))
      .then(() => self.skipWaiting())
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches.keys().then((cacheNames) => Promise.all(
      cacheNames
        .filter((name) => name !== CACHE_NAME)
        .map((name) => caches.delete(name))
    )).then(() => self.clients.claim())
  );
});

self.addEventListener('fetch', (event) => {
  const { request } = event;

  // Solo lecturas propias: ni WebSocket, ni POST, ni terceros.
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;
  if (url.pathname === '/ws' || url.pathname.startsWith('/api/')) return;

  // Navegación: red primero, para que un despliegue nuevo se vea al recargar, y
  // caché solo como respaldo sin conexión.
  if (request.mode === 'navigate') {
    event.respondWith(
      fetch(request).then((response) => {
        const copy = response.clone();
        caches.open(CACHE_NAME).then((cache) => cache.put(request, copy));
        return response;
      }).catch(() => caches.match(request).then((cached) => cached || caches.match('/index.html')))
    );
    return;
  }

  // Estáticos: caché primero, que es lo que hace que la PWA arranque al instante.
  event.respondWith(
    caches.match(request).then((cached) => {
      if (cached) return cached;
      return fetch(request).then((response) => {
        if (response && response.status === 200 && response.type === 'basic') {
          const copy = response.clone();
          caches.open(CACHE_NAME).then((cache) => cache.put(request, copy));
        }
        return response;
      });
    })
  );
});
