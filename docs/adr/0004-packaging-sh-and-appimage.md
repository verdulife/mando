# ADR 0004 — Distribución: `install.sh` + AppImage con binario estático

- Estado: aceptada
- Fecha: 2026-12-05

## Contexto

Requisito del usuario: un único instalador descargable desde GitHub Releases,
sin ninguna configuración técnica, que contenga sus dependencias y lo haga todo
con comprobaciones. Se descartan `.rpm` y `.tar.zst`.

## Decisión

1. **El binario se compila estático (`x86_64-unknown-linux-musl`).** Esto no es
   un detalle: es la razón por la que un solo `install.sh` puede servir a Ubuntu,
   Debian, Arch y Fedora. Un binario enlazado a glibc obligaría a paquetes por
   distro; un binario estático no tiene dependencias compartidas que resolver,
   así que `.deb` y `.rpm` dejan de aportar nada.
2. **Dos artefactos publicados por release:**
   - `mando-installer.sh` — detecta distro y arquitectura, verifica el SHA-256,
     instala el binario, la regla udev, el módulo en `modules-load.d` y la unidad
     `systemd --user`, recarga udev y termina ejecutando `mando doctor`.
   - `mando.AppImage` — comodidad sin instalar. No puede instalar la regla udev
     por sí solo, así que en el primer arranque reutiliza la misma ruta
     `mando doctor --fix-udev` que el instalador.
3. **Integridad:** `SHA256SUMS` y attestation de procedencia de GitHub en cada
   release.
4. **Root una sola vez.** La regla udev usa `TAG+="uaccess"`, que da acceso por
   ACL de logind al usuario de la sesión activa. Nadie se añade al grupo `input`
   y el uso diario no requiere `sudo`.
5. **Idempotencia y reversibilidad:** el instalador detecta instalaciones
   previas y migra la configuración sin sobrescribirla; `mando uninstall`
   deshace todo y conserva `~/.config/mando/` salvo `--purge`.
6. **Comprobaciones que bloquean:** el instalador falla con código distinto de
   cero si `mando doctor` no pasa, e incluye una prueba funcional que crea un
   mando de prueba, verifica que aparece en `/dev/input/by-id` y lo destruye.

## Consecuencias

- Dos artefactos que mantener en lugar de seis, y una sola ruta de código para
  los permisos.
- Si más adelante se quisiera aparecer en un centro de software, `dist` puede
  volver a generar `.deb`/`.rpm` desde la misma configuración sin rediseñar nada.
- Sin gestor de paquetes no hay actualizaciones automáticas: el propio
  `install.sh` actúa como actualizador al reejecutarse, y `mando doctor` informa
  de la versión instalada frente a la última publicada.
