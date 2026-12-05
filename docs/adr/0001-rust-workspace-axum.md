# ADR 0001 — Rust workspace con axum, y por qué no se reescribe el frontend

- Estado: aceptada
- Fecha: 2026-12-05

## Contexto

La aplicación actual es un único archivo `src/server.ts` de Bun que hace de
servidor HTTP, WebSocket, mDNS, panel de administración y puente a ViGEm. El
frontend son Web Components nativos sin bundler que hablan un protocolo JSON
muy pequeño.

## Decisión

1. Reimplementar el servidor en Rust, como workspace de crates con fronteras
   explícitas: `mando-core` (dominio, sin I/O), `mando-input` (backends de
   entrada), `mando-server` (HTTP/WS), `mando-app` (binario, CLI, diagnóstico).
2. Usar `axum` sobre `tokio` para el servidor: un mismo router sirve estáticos,
   la API y el WebSocket, y se puede probar sin abrir un puerto
   (`Router::oneshot`).
3. **No reescribir el frontend en esta migración.** El protocolo JSON del
   navegador se reimplementa de forma idéntica, de modo que la webapp existente
   funciona sin cambios contra el binario nuevo. Eso convierte "empezar de cero"
   en una migración con criterio de éxito objetivo en vez de una apuesta.

## Consecuencias

- Positivas: se puede verificar paridad comportamiento a comportamiento; el
  binario no arrastra runtime de JavaScript; los crates se testean por separado.
- Negativas: el proyecto sigue siendo "Rust + JS". Se acepta a propósito: la
  paridad manda sobre la pureza, y el frontend se puede migrar después sin
  presión.
- Toda decisión de plataforma vive detrás del trait `VirtualPad`, no en el
  servidor.
