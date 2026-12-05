# ADR 0002 — Mando virtual en Linux mediante `uinput` con identidad Xbox 360

- Estado: aceptada
- Fecha: 2026-12-05

## Contexto

En Windows el mando virtual lo crea ViGEmBus. En Linux no hay equivalente
instalable sin compilar un módulo de kernel. Hace falta que Steam, Proton, SDL y
los juegos reconozcan el dispositivo como un mando Xbox 360 real.

## Decisión

Crear el dispositivo con **`/dev/uinput`**, que es el mecanismo oficial del
kernel para que userspace cree dispositivos de entrada. No se instala ningún
driver propio.

Identidad declarada al crear el dispositivo:

| Campo | Valor |
|---|---|
| `name` | `Microsoft X-Box 360 pad` |
| `bustype` | `BUS_USB` |
| `vendor` | `0x045e` |
| `product` | `0x028e` |
| `version` | `0x0114` |

Capacidades: `EV_KEY` (`BTN_SOUTH/EAST/NORTH/WEST`, `BTN_TL/TR`,
`BTN_TL2/TR2`, `BTN_SELECT`, `BTN_START`, `BTN_THUMBL/THUMBR`), `EV_ABS`
(`ABS_X/Y`, `ABS_RX/RY` en `-32768..32767`; `ABS_Z/RZ` en `0..255`) y `EV_FF`
para vibración.

Esa identidad es lo que hace que SDL, que llevan incorporado el mapeo por
VID/PID, muestre un mando Xbox 360 y no un "dispositivo desconocido".

## Consecuencias

- Cada cliente tiene un actor propietario del descriptor de `uinput`, que corre
  en su propio hilo bloqueante. Los reportes nunca se entrelazan.
- Al desconectar un cliente se cierra el descriptor: **el kernel libera solo
  todos los botones y ejes**. El bug de "botón pegado" desaparece por diseño, no
  por código defensivo.
- Los gatillos pasan a ser ejes reales `0..255`, no un booleano.
- La vibración del juego puede devolverse al móvil (`navigator.vibrate`), algo
  que hoy no existe.
- Permisos: requiere la regla udev del ADR 0004. Sin ella, `mando doctor`
  falla de forma explícita y explica qué falta.
