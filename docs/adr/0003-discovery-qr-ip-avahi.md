# ADR 0003 — Descubrimiento: QR con IP primero, `mando.local` vía Avahi, nunca el puerto 5353

- Estado: aceptada
- Fecha: 2026-12-05

## Contexto

El usuario propuso `mando.localhost` como nombre sencillo que no dé problemas.
Necesitamos algo que el iPhone resuelva y que no choque con nada.

## Decisión

1. **`.localhost` queda descartado.** Por RFC 6761 §6.3, todo nombre que termina
   en `.localhost` lo resuelven todos los resolvers, y los navegadores lo
   fuerzan, a `127.0.0.1`. En el iPhone, `mando.localhost` apuntaría al propio
   iPhone, no al PC. No es un riesgo de configuración: es imposible.
2. **Vía primaria: IP + código QR.** La IP del PC en la LAN, mostrada y
   codificada en QR por el panel de administración. Cero tecleo, cero
   dependencias.
3. **Vía secundaria: `mando.local` publicado a través de Avahi por D-Bus**
   (`org.freedesktop.Avahi` → `Server.EntryGroupNew` + `AddService`).
4. **Prohibido abrir el puerto 5353.** Verificado en la máquina de desarrollo:
   `avahi-daemon` ya lo ocupa. Una librería mDNS que abra su propio socket
   chocaría con Avahi en la primera distro de escritorio.

## Consecuencias

- Cero conflictos de puerto por construcción: reutilizamos el responder del
  sistema o no publicamos nada.
- Si Avahi no está, Mando funciona igual y `mando doctor` informa de que solo
  hay IP y QR. Descubrimiento es comodidad, nunca un requisito.
- No se introduce ninguna dependencia nativa: `zbus` es Rust puro.
