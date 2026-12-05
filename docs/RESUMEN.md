# Resumen de lo hecho hasta ahora

Este documento cuenta, en orden, qué se construyó en este repositorio, cómo funciona por dentro, qué errores aparecieron y cómo se corrigieron, qué está verificado y qué falta. Complementa al [README](../README.md), que es la guía de uso.

## 1. Qué es esto

Un conjunto de programas en **Rust** que trabajan con archivos `.smbp` de **Machine Expert Basic / SoMachine Basic** (controladores Schneider M221, por ejemplo el TM200CE24T):

| Programa | Para qué sirve |
|---|---|
| `smbp-view` | Lee un `.smbp` y genera una página HTML con todos los POU y rungs dibujados (contactos, bobinas, temporizadores, contadores, tambor, comparaciones, operaciones). También resume el proyecto (`--info`) y revisa que las conexiones de la grilla cierren (`--check`). **Es un HTML estático: no simula.** |
| `smbp-sim` | Simula el programa scan a scan, manejado por un guion de texto (`set`, `run`, `expect`, `dump`...). Sirve para probar un programa sin escribir Rust. |
| `smbp-web` | Levanta un servidor local y abre el navegador con el ladder **en vivo**: tabla de entradas (pulsador y fijo), deslizadores de entradas analógicas, tabla de salidas, enlaces salida → entrada, y los cables se pintan según la energía de cada rung. **Es el que se usa para simular.** |

Todos comparten la misma librería (`smbp`), así que lo que se ve, lo que se revisa y lo que se simula sale del mismo modelo del programa.

**Lo que NO hace:** no crea ni edita archivos `.smbp`; sólo los lee. Tampoco se conecta a un controlador real.

## 2. Cronología

### Fase 1 — Lector y visualizador (2 de diciembre)

1. Se analizaron dos proyectos exportados en XML (un ejemplo con todos los tipos de bloque y un proyecto de bombeo con variador) para entender cómo guarda Machine Expert Basic el ladder.
2. Se escribió el modelo de datos (`model.rs`), el parser XML (`parser.rs`, con la única dependencia `roxmltree`), el dibujo SVG de cada rung (`render.rs`) y la página HTML completa (`html.rs`), más la CLI `smbp-view`.
3. Se dibujó cada rung y se comparó con su lista de instrucciones (IL) para comprobar que el dibujo y la lógica coinciden.

### Fase 2 — Simulador (3 de diciembre)

El trabajo se repartió en dos tandas:

- **Primera tanda** (PR #1, "Simulador"): memoria y operandos (`memory.rs`), parser y evaluador de expresiones de `Comparison`/`Operation` (`expr.rs`) y la lógica de temporizadores TON/TOF/TP, contadores y tambor (`blocks.rs`). Esa tanda se cortó antes de subir el motor, y `main` quedó sin compilar porque `lib.rs` declaraba módulos que no existían.
- **Segunda tanda**: se completaron `sim.rs` (el motor de scan), `script.rs` (guiones de prueba) y `sim_main.rs` (el programa `smbp-sim`), con tests de comportamiento y un ejemplo (`examples/bomba1.txt`). Con eso `main` volvió a compilar.

Se probó contra el proyecto real: el rung «Bomba 1» (temporizador `%TM0` de 3 s) se comporta como esperado y los 31 rungs corren sin operandos ni expresiones desconocidas.

### Fase 3 — Corrección del validador (3 de diciembre)

Al abrir en el navegador otro proyecto del usuario (control de bombas de agua con luces, que usa rungs `MULTIFB`), dos rungs mostraban «Conexiones sin cerrar» aunque el ladder estaba bien. La causa estaba en el validador (ver sección 5). Se corrigió, y además los avisos ahora indican fila y columna.

### Fase 4 — Simulación en el navegador (3–4 de diciembre)

A pedido: poder activar entradas desde una tabla, con dos modos (pulso mientras se aprieta y fijo), y conectar salidas a entradas (por ejemplo, que `%Q0.1` active `%I0.3`). Se hizo con un servidor HTTP local escrito con la librería estándar de Rust (`web.rs`) y una página con JS/CSS propios (`src/web/`), de modo que **todos los cálculos siguen en Rust**.

### Fase 5 — Continuación y tests de elementos nuevos (4 de diciembre)

Una nueva sesión retomó el trabajo donde lo dejó la anterior. Qué se hizo:

- Se revisó el repositorio completo en `main` (README, este resumen, historial y el motor `src/sim.rs`). **No había nada a medias**: el último commit anterior ya dejaba código, tests y documentación subidos.
- Se comprobó leyendo `sim.rs` que ya trata `FallingEdge` y `NegatedCoil`, aunque nunca aparecieron en archivos reales.
- Se agregó `tests/elementos_extra.rs` con tres tests nuevos y fixtures mínimos: `FallingEdge` (dispara sólo al bajar la entrada, un scan), `NegatedCoil` (vale 1 sin energía, 0 con energía) y `ResetCoil` (sólo baja el bit cuando hay energía). No se tocó nada de `src/`.
- **Advertencia importante:** esa sesión no tenía Rust ni `cargo`, así que los tres tests se escribieron **sin compilarlos ni correrlos**. Los subió directo a `main`. Lo primero que hay que hacer es mirar el resultado de GitHub Actions: si falla algo, puede ser un error del test (por ejemplo, de sintaxis) o un bug real del parser/simulador (por ejemplo, que no reconozca el `ElementType` `FallingEdge` o `NegatedCoil`).
- Quedó además una rama `tests-elementos-extra` con una versión anterior de los mismos tests; es redundante y se puede borrar.

### Fase 6 — Verificación con compilador y entradas analógicas (5 de diciembre)

Una sesión que **sí tenía Rust** (cargo 1.75) retomó el trabajo:

- **Se compiló y corrió todo `main`**: `cargo test` pasa completo. Esto confirma que los 3 tests de la fase 5 (`FallingEdge`, `NegatedCoil`, `ResetCoil`) compilan y pasan: el simulador ya manejaba esos elementos. Sigue pendiente verificarlos contra un `.smbp` real.
- **Entradas y salidas analógicas**: `web.rs` detecta las direcciones `%IW<n>.<m>` y `%QW<n>.<m>` buscándolas en operandos y expresiones de los rungs y en el texto del XML. Nuevo pedido `POST /api/analog?a=%IW0.100&v=5000`; el valor se escribe en la memoria en cada scan. `/api/info` y `/api/state` incluyen `ain` y `aout`, y la página muestra un deslizador por entrada analógica y el valor de cada salida analógica.
- **Rango configurado en el `.smbp`**: el usuario cargó su proyecto real de bombeo con variador, que tiene entradas 0–10 V con mínimo 0 y máximo 1000 y una salida de 0–5 V con rango 0–5000, y el deslizador llegaba hasta 10000. Ahora `read_analog_ranges` busca, para cada dirección `%IW`/`%QW`, el elemento XML que la contiene y toma los valores de sus elementos hijos cuyo nombre contiene `min` y `max`. El deslizador, la validación de `/api/analog` (400 fuera de rango) y el valor inicial (el mínimo) usan ese rango; si no se encuentra, vale 0 a 10000. `/api/info` ahora trae `min` y `max` de cada analógica, y la tabla de salidas analógicas muestra el rango.
- **`smbp-web` imprime al iniciar una línea por analógica** con su rango y si vino del `.smbp` o es el valor por defecto (por ejemplo `analógica %IW0.100: 0 a 1000 (del .smbp)`). Sirve para comprobar de un vistazo si se leyó bien.
- **Qué no se pudo verificar:** la lectura del rango se probó con XML de prueba armado con los nombres `Minimum`/`Maximum` y `MinValue`/`MaxValue`; no se vio el `.smbp` real, así que los nombres exactos de etiqueta que usa Machine Expert Basic son una suposición. Si la línea de inicio dice «por defecto, no se encontró en el .smbp», hay que mirar el XML real y ajustar `read_analog_ranges`.
- Tests nuevos: `entradas_analogicas_se_detectan_y_se_escriben` y `rango_analogico_se_lee_de_la_configuracion` en `tests/web.rs`. En total `cargo test` pasa 51 tests (a mano, no se miró GitHub Actions).
- **Probado en un navegador real** (Chromium con Playwright) con un proyecto mínimo: una comparación `%IW0.100 > 5000` que enciende `%Q0.0`. Al mover el deslizador por encima de 5000 se muestra el valor, el rung se energiza y la salida se enciende; al bajarlo se apaga. Sin errores de consola. Además, el usuario confirmó que la simulación anda con su proyecto real de bombeo.
- Si el repositorio recibe cambios de otra sesión mientras se trabaja, conviene hacer `git pull` antes de editar `docs/RESUMEN.md`: esta sesión descubrió que su copia local estaba desactualizada.

## 3. Cómo se interpreta el archivo `.smbp`

El `.smbp` que se leyó es un XML (`ProjectDescriptor`). Cada rung es una grilla de filas × 11 columnas (la 0 junto al riel izquierdo, la 10 para las salidas):

- `Row`/`Column` es la celda **ancla** de cada elemento. Los bloques y cajas ocupan más celdas: `Timer` 2×2, `Counter` 2×4, `Drum` 2×2, `Comparison` y `Operation` 2×1.
- `ChosenConnection` indica hacia dónde se conecta: `Left` (recibe de la columna anterior o del riel), `Right` (su salida sigue a la derecha) y `Up`/`Down` (su nodo de salida, el borde derecho, se une con el de la fila de arriba/abajo; así se arman las ramas en paralelo).
- En los bloques, los pines se leen por fila: temporizador `IN`→`Q`; contador `R, S, CU, CD`→`E, D, F`; tambor `R, U`→`F`. El pin `k` está en la fila `Row + k`.
- La configuración de cada bloque (preset, base de tiempo, tipo) está en las secciones `Timers`, `Counters` y `Drums`, no en el rung.

Esta interpretación se dedujo de los archivos, no de documentación oficial: se verificó comparando contra las listas de instrucciones y con la validación de conexiones (`--check`).

## 4. Cómo funciona por dentro

### Simulación (`sim.rs`)

- Cada rung se evalúa como **flujo de energía** sobre la grilla, columna por columna. Cada nodo de salida vale verdadero si le llega energía; los nodos unidos por tramos verticales forman una rama en paralelo y se combinan con OR.
- Los POU y rungs se ejecutan en orden; las bobinas escriben la memoria al instante, así que un rung ve lo que escribieron los anteriores dentro del mismo scan.
- Elementos soportados: contactos normales, negados y de flanco; bobinas normal, set, reset y negada; comparaciones y operaciones (`:=`, `INC`, `DEC`, `+ - * / MOD`, `AND/OR/XOR`, `ABS`, `SQRT`, desplazamientos); temporizadores TON/TOF/TP; contadores; tambor.
- Las palabras `%MW` se ajustan a 16 bits y las `%MD` a 32. Bits de sistema: `%S0`, `%S1`, `%S13` (primer scan) y los relojes `%S4`, `%S5`, `%S6`, `%S7` como ondas cuadradas.
- Por defecto cada scan avanza 10 ms de tiempo simulado.

### Simulación web (`web.rs` + `src/web/`)

- Un hilo avanza la simulación en **tiempo real** (con velocidades x1, x5, x20 y x100) y otro atiende HTTP. Escucha sólo en `127.0.0.1` y rechaza pedidos cuyo `Host` no sea local.
- Las entradas y salidas digitales se leen de la configuración de hardware del `.smbp`; si no está, se deducen de los rungs.
- **Pulsar**: la entrada vale 1 mientras mantengas el botón apretado. **Fijo**: queda en 1 hasta que destildes la casilla.
- **Enlaces**: una entrada vale 1 si está forzada a mano **o** si alguna salida enlazada a ella vale 1. El enlace tiene un scan de retraso, como un cableado real.
- Los cables se pintan según la energía de su nodo, así se ve hasta dónde llega la energía y dónde se corta.

## 5. Errores encontrados y cómo se resolvieron

| Qué pasó | Causa | Solución |
|---|---|---|
| El validador marcaba conexiones sin cerrar en contadores y tambor. | Se suponía que `Left`/`Right` de un bloque se referían al pin de la primera fila. En realidad significan «algún pin de entrada/salida está conectado» (el tambor se alimenta por `U`, fila 1). | El validador y el dibujo ahora revisan cada pin por su fila. |
| Dos rungs `MULTIFB` mostraban «Conexiones sin cerrar» (`%TM4` y `%TM6`). | En esos rungs el temporizador viene con `Left` y sin `Right`, aunque su salida `Q` está cableada. El validador exigía el `Right`. | Un bloque alimenta por sus pines de salida aunque no traiga `Right`. Hay tests de regresión. Los avisos ahora dicen fila y columna. |
| El primer guion de prueba del simulador no activaba `%TM0`. | No era un error del simulador: otro rung escribe `%M22` en cada scan y pisaba la entrada forzada. | Se usó `%M5`, que sólo cambia por sus propias condiciones. |
| Un HTML viejo seguía mostrando un aviso ya corregido. | El `.html` es un archivo estático: no cambia al actualizar el programa. | Hay que volver a generarlo con `smbp-view` después de actualizar. |
| El usuario generó el HTML y no podía simular ni veía un botón para hacerlo. | Usó `smbp-view`, que sólo dibuja. La simulación es de `smbp-web`. | Se le indicó ejecutar `cargo run --release --bin smbp-web -- "ruta\proyecto.smbp"` en la carpeta del repo (con `--puerto N` si el 8080 está ocupado). Pendiente: que `smbp-view` avise que no simula. |
| El deslizador analógico llegaba a 10000 aunque el módulo estaba configurado de 0 a 1000. | El rango estaba fijo en el código. | Se lee el mínimo y máximo del `.smbp` (ver fase 6). |

## 6. Qué está verificado

- **46 tests automáticos** pasaron (`cargo test`) hasta la fase 4: lector, validación de grilla, dibujo, memoria, expresiones, bloques, simulación (enclavamiento, TON, contador, comparación/operación, flanco), guion, API web, enlaces y un servidor real por socket. GitHub Actions los corre en cada cambio.
- Los **3 tests de la fase 5** (`tests/elementos_extra.rs`) se compilaron y pasaron en la fase 6. Con las pruebas analógicas, `cargo test` suma **51 tests** en verde (a mano, no en GitHub Actions: conviene mirar también el resultado del CI).
- Contra **dos proyectos reales** (37 rungs en total) todas las conexiones cierran y el dibujo coincide con la lista de instrucciones de cada rung. Otro proyecto del usuario (control de bombas de agua, 7 POU y 30 rungs) y uno de un amigo también se abrieron correctamente en su computadora.
- La página en vivo se probó en un navegador real: pulsar mientras se mantiene, fijo, enlaces y coloreado de cables, sin errores de consola. El usuario confirmó que anda con su proyecto de bombeo con variador (14 entradas y 10 salidas digitales).

## 7. Límites conocidos y pendientes

- **No se comparó contra el simulador oficial ni contra un controlador real.** Todo se verificó con los archivos de ejemplo y con tests propios; conviene contrastar proyectos importantes con Machine Expert Basic.
- Tipos de elemento nunca vistos en archivos reales: `FallingEdge` y `NegatedCoil` están previstos por analogía (y tienen tests con fixtures mínimos que pasan, pero no se vieron en un archivo real). Otros bloques de la M221 (PID, registros de desplazamiento, etc.) y las subrutinas se muestran como «tipo desconocido» y el simulador avisa que no los soporta.
- No está simulado: números reales (`%MF`), contadores rápidos `%HSC`, PWM/PLS, mensajes `%MSG`, ni la imagen de E/S al inicio y fin del scan (las salidas se escriben al instante).
- Las entradas analógicas tienen deslizador con el rango mínimo–máximo del `.smbp` (valor crudo), pero **sin conversión a voltios** ni enlace salida analógica → entrada analógica. La lectura del rango depende de que las etiquetas del XML contengan `min` y `max`; no se verificó con el archivo real.
- Si el `.smbp` fuera un ZIP en vez de XML plano, el lector avisa pero todavía no lo abre.
- Ideas a futuro: compilar a WebAssembly para usar el lector en el simulador web, poder editar o crear `.smbp` (requiere conservar todo el XML original para no perder la configuración de hardware) y mostrar el ladder en vivo también en `smbp-view`.

## 8. Próximos pasos sugeridos (ordenados)

Pensados para una sesión que **sí pueda compilar** (`cargo build && cargo test`) antes de subir nada:

1. **Confirmar con el proyecto real que el rango analógico se lee** (mirar la línea «analógica ...» al iniciar `smbp-web`) y mirar el resultado de GitHub Actions. Si dice «por defecto», ajustar `read_analog_ranges` a las etiquetas reales del XML.
2. **Que `smbp-view` avise** (en consola y en el HTML) que no simula y que para eso se usa `smbp-web`.
3. **Abrir `.smbp` en formato ZIP** (hoy el lector sólo avisa).
4. **Enlace salida analógica → entrada analógica** y, si hace falta, mostrar la conversión a voltios.
5. **Números reales `%MF`** en `memory.rs` y `expr.rs`.
6. **Energía en vivo en `smbp-view`**, reutilizando el coloreado que ya existe en `smbp-web`.
7. Conseguir un `.smbp` real que use `FallingEdge`/`NegatedCoil` para confirmar su XML.

Nota: la «imagen de E/S del scan» (leer entradas al inicio y escribir salidas al final) se descartó por ahora. El simulador es de un solo hilo y las entradas sólo cambian entre scans, así que casi no cambiaría el comportamiento observable.

## 9. Mapa de archivos

```
src/model.rs      modelo de datos, geometría y validación de la grilla
src/parser.rs     XML -> modelo (acepta BOM UTF-8 y UTF-16)
src/render.rs     un rung -> SVG
src/html.rs       proyecto completo -> HTML autocontenido
src/main.rs       programa smbp-view
src/memory.rs     operandos (%I, %M, %MW, %TM0.V...) y memoria
src/expr.rs       expresiones de Comparison / Operation
src/blocks.rs     temporizador, contador y tambor
src/sim.rs        motor de scan
src/script.rs     guion de texto para el simulador
src/sim_main.rs   programa smbp-sim
src/web.rs        servidor local y estado en vivo
src/web/          página en vivo (live.js, live.css)
src/web_main.rs   programa smbp-web
tests/            tests de lectura, simulación, bloques MULTIFB, web y elementos extra
examples/         guion de ejemplo para smbp-sim
.github/          integración continua (cargo test)
```
