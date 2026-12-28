# Resumen de lo hecho hasta ahora

Este documento cuenta, en orden, qué se construyó en este repositorio, cómo funciona por dentro, qué errores aparecieron y cómo se corrigieron, qué está verificado y qué falta. Complementa al [README](../README.md), que es la guía de uso.

## 1. Qué es esto

Un conjunto de programas en **Rust** que trabajan con archivos `.smbp` de **Machine Expert Basic / SoMachine Basic** (controladores Schneider M221, por ejemplo el TM200CE24T):

| Programa | Para qué sirve |
|---|---|
| `smbp-view` | Lee un `.smbp` y genera una página HTML con todos los POU y rungs dibujados (contactos, bobinas, temporizadores, contadores, tambor, comparaciones, operaciones). También resume el proyecto (`--info`) y revisa que las conexiones de la grilla cierren (`--check`). **Es un HTML estático: no simula ni edita.** |
| `smbp-sim` | Simula el programa scan a scan, manejado por un guion de texto (`set`, `run`, `expect`, `dump`...). Sirve para probar un programa sin escribir Rust. |
| `smbp-web` | Levanta un servidor local y abre el navegador con el ladder **en vivo**: tabla de entradas (pulsador y fijo), deslizadores de entradas analógicas, tabla de salidas, enlaces salida → entrada, y los cables se pintan según la energía de cada rung. **Es el que se usa para simular y, con el botón «✎ Modo edición», para editar y guardar el ladder.** |

Todos comparten la misma librería (`smbp`), así que lo que se ve, lo que se revisa y lo que se simula sale del mismo modelo del programa.

**Lo que NO hace:** no se conecta a un controlador real, y la edición todavía no cubre temporizadores ni contadores nuevos (los tambores `%DRn` sí se pueden crear y configurar desde el editor; ver sección 7).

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
- **Qué no se pudo verificar:** la lectura del rango se probó con XML de prueba armado con los nombres `Minimum`/`Maximum` y `MinValue`/`MaxValue`; no se vio el `.smbp` real, así que los nombres exactos de etiqueta que usa Machine Expert Basic eran una suposición. El usuario confirmó después que anda con su proyecto.
- Tests nuevos: `entradas_analogicas_se_detectan_y_se_escriben` y `rango_analogico_se_lee_de_la_configuracion` en `tests/web.rs`.
- **Probado en un navegador real** (Chromium con Playwright) con un proyecto mínimo: una comparación `%IW0.100 > 5000` que enciende `%Q0.0`. Al mover el deslizador por encima de 5000 se muestra el valor, el rung se energiza y la salida se enciende; al bajarlo se apaga. Sin errores de consola.
- Si el repositorio recibe cambios de otra sesión mientras se trabaja, conviene hacer `git pull` antes de editar `docs/RESUMEN.md`: esta sesión descubrió que su copia local estaba desactualizada.

### Fase 7 — Edición del ladder dentro del programa (5 de diciembre)

A pedido del usuario: poder modificar y guardar el programa dentro de `smbp-web`, con una lista de bloques disponibles y poder dibujar y borrar los conectores.

- **Módulo `src/edit.rs`**: edita el **texto XML original** usando los rangos de bytes de `roxmltree`; no reescribe el archivo. Así la configuración de hardware, los temporizadores, los contadores y todo lo que el programa no interpreta quedan intactos (hay un test que lo comprueba). Cada resultado se vuelve a leer antes de aceptarlo; si no se puede leer, se rechaza.
- **Operaciones**: colocar un elemento (si la celda tenía un cable, lo reemplaza), borrar, cambiar dirección/expresión/conexiones izquierda y derecha, **alternar el conector vertical** entre una celda y la de abajo, agregar y borrar rungs. Los elementos nuevos copian el formato exacto de otro elemento del mismo tipo del archivo (si existe), con el símbolo y el comentario vacíos.
- **Conector vertical**: se codifica como `Down` en el elemento de arriba y `Up` en el de abajo, en la columna de salida. Si la celda de abajo está vacía se crea un elemento `VerticalLine` auxiliar, que se borra solo al quitar el conector. Al unir dos filas, la salida derecha de la rama de abajo se quita si no lleva a nada (así no queda «colgando»). Con eso se arma un paralelo (OR) y el simulador lo resuelve bien: hay un test que dibuja `%I0.0` en paralelo con `%I0.1` y comprueba la salida.
- **Validaciones**: contactos y bobinas exigen dirección; comparaciones y operaciones exigen expresión; no se pisa un elemento que ocupa celdas vecinas; los bloques de 2 columnas deben entrar en la grilla de 11.
- **Servidor (`web.rs`)**: `POST /api/edit?op=place|delete|set|vlink|addrung|delrung|undo` y `POST /api/save?mode=copy|overwrite`. Cada cambio recarga el proyecto (el simulador se reinicia, pero se conservan entradas forzadas, enlaces y velocidad) e incrementa una revisión; la página se vuelve a cargar sola. Hay historial para **deshacer** (hasta 100 pasos). **Guardar copia** escribe `nombre_editado.smbp` junto al original; **Guardar sobre el original** crea antes `nombre.smbp.bak` (sólo la primera vez, para no pisar la copia buena) y conserva el BOM UTF-8 si el original lo tenía.
- **Interfaz (`live.js`)**: botón «✎ Modo edición». Con él activo aparecen sobre cada rung las celdas clicables (una fila extra libre para agregar ramas), las herramientas **Seleccionar**, **Conector vertical** y **Borrar**, la **lista de bloques** (contacto NA y NC, flanco de subida y bajada, bobina, bobina negada, Set, Reset, comparación, operación y cable horizontal; temporizador, contador y tambor aparecen deshabilitados), campos de dirección y expresión, un panel del elemento seleccionado (cambiar dirección o expresión, conexiones izquierda/derecha, borrar elemento o rung, agregar rung) y los botones Deshacer, Guardar copia y Guardar sobre el original. Muestra «● cambios sin guardar».
- **Probado en un navegador real** (Chromium con Playwright): se activó el modo edición, se colocó un contacto `%I0.1` en la segunda fila, se unió en paralelo con el conector vertical, se forzó `%I0.1` y la salida se encendió con el rung energizado; un error (bobina sin dirección) mostró su mensaje; se guardó una copia y se deshizo el último cambio.
- Tests nuevos en `tests/edicion.rs` (10). En total `cargo test` pasa **61 tests** desde un clon limpio de `main` (a mano, no se miró GitHub Actions).
- **Un tropiezo de la sesión:** los archivos se subieron en varios commits y por unos minutos `main` quedó sin compilar (`web_main.rs` ya llamaba a `enable_edit`, que todavía no estaba en `web.rs`). Se resolvió con el commit siguiente; la lección es subir los cambios que dependen entre sí en un solo commit.

### Fase 8 — Aviso de vista estática y verificación (6 de diciembre)

Una nueva sesión retomó el trabajo donde lo dejó la fase 7. Qué se hizo:

- Se instaló Rust (cargo 1.75, por `apt`) y se comprobó que `cargo test` pasa completo en `main` (61 tests) antes de tocar nada.
- **`smbp-view` ahora avisa que no simula ni edita**: la consola imprime una nota al terminar y el HTML trae un recuadro en el menú lateral que manda a `smbp-web` (cierra el paso 4 de la lista anterior).
- Test nuevo `html_avisa_que_es_estatico` en `tests/lectura.rs`. En total `cargo test` pasa **62 tests** desde un clon limpio (a mano, no se miró GitHub Actions).
- **Un tropiezo de la sesión (repetido):** el cambio se subió en dos commits y por unos minutos `main` tuvo un test que fallaba (`html_avisa_que_es_estatico` sin el cambio de `html.rs`). Se corrigió con el commit siguiente. Antes de subir conviene listar los archivos con `git status` y subir todos juntos.

### Fase 9 — Revisión integral y correcciones (27 de diciembre)

**Nota para futuras IAs:** Hola, soy **Antigravity** (corriendo sobre **Gemini Helium**), desarrollado por Google DeepMind. Entré a esta sesión a pedido del usuario para analizar todo el repositorio, detectar mejoras y bugs concretos, aplicarlos y dejar los tests en verde. Antes de tocar nada ya había cambios locales sin commitear (reales `%MF`, `wasm/`, soporte de tambores `%DRn`, lanzador `smbp-abrir`, enlaces analógicos) y `cargo test` pasaba 67 tests.

Qué se corrigió y mejoró:

- **Simulación, expresiones y operandos (`src/sim.rs`, `src/expr.rs`, `src/memory.rs`)**:
  - El reloj `%S4` ahora alterna correctamente cuando `scan_ms` es `>=` al período (antes quedaba trabado en `1` con `scan_ms = 10` por defecto).
  - `Operand::WordBit` (`%QW0.100:X0`) ahora usa `pending_word_outputs` durante el scan para aplicarse al final, igual que `%QW`.
  - `is_bool` en `expr.rs` ahora reconoce bits (`%I`, `%Q`, `%M`, `%MW0:X0`) y campos booleanos de bloques (`Q`, `E`, `D`, `F`), arreglando `NOT %M0`.
  - Se eliminó la recursión mutua entre `eval` y `eval_real` al evaluar `SHL`/`SHR`/`ROL`/`ROR` con reales `%MF` (antes `SHL(SHL(%MF0, 1), 1)` causaba stack overflow). También se ordenó el error de «función no soportada» antes de verificar argumentos.
  - `parse_operand` ahora rechaza `%MF0.1` (antes caía como `Operand::Word`) y valida que `:X` se aplique solo a palabras y dentro de su ancho (`0..=15` en 16 bits, `0..=31` en 32 bits).
- **Renderizado SVG (`src/render.rs`)**:
  - `render_rung_svg_with_energy` ahora marca los elementos energizados en una sola pasada en lugar de usar `svg.replacen(...)` en bucle.
  - `draw_block` ahora dibuja cables de entrada provenientes de otro bloque aunque ese bloque no traiga `Right` (rungs `MULTIFB`).
  - Cada `<svg>` expone `data-cell-w`, `data-cell-h`, `data-pad-l` y `data-pad-t` para evitar duplicar constantes geométricas en el cliente JS.
- **Servidor web y seguridad (`src/web.rs`)**:
  - `Live::reload()` ahora conserva `analog_links` al editar (antes se perdían los enlaces `%QW → %IW` tras cada edición).
  - Validación exacta del header `Host` (`127.0.0.1` o `localhost`, con puerto opcional; antes `starts_with` permitía `localhost.evil.com`).
  - Protección CSRF en `POST` verificando `Origin` y `Sec-Fetch-Site`.
  - Guardado atómico en `api_save` (archivo temporal + `rename`).
  - Buffer de cabecera ampliado de 16 KB a 32 KB; `drum_config` ya no exige `pou`.
  - Nuevo endpoint `/api/analog-clear` para quitar un override manual de entrada analógica.
  - `/api/state` ahora incluye `reals` (`%MF`), `dr` (tambores `%DRn`) y `ain_manual`.
  - `read_analog_ranges` evita falsos positivos con etiquetas que contengan `minute`, `terminal` o `admin`.
- **Interfaz en vivo (`src/web/live.js`)**:
  - Lee la geometría de la grilla desde los atributos `data-*` del SVG.
  - Sincroniza checkboxes **Fijo** (sin interferir con el pulsador **Pulsar** gracias al estado `pressing`) y sliders analógicos tras recargar por edición.
  - Botón **Auto** en entradas analógicas forzadas manualmente y `step = 1` en sliders.
  - Muestra reales `%MF` en la tabla de memoria y tambores `%DRn` junto a temporizadores y contadores.
  - Se quitó `pou: 0` fijo al enviar `drum_config`.
- **Editor XML (`src/edit.rs`)**:
  - `find_tag` usa rangos de bytes de `roxmltree` en la raíz del fragmento (con fallback por texto); `insert_entity` y `add_rung` toleran espacios antes del cierre.
  - `place()` valida sintaxis de direcciones y expresiones al colocar un elemento (`parse_operand`, `parse_expr`, `parse_stmt`).
- **Tests, `.gitignore` y documentación**:
  - Tests de regresión agregados en `src/memory.rs`, `src/expr.rs`, `tests/simulacion.rs`, `tests/bloques_sin_right.rs`, `tests/web.rs` y `tests/edicion.rs`.
  - **72 tests pasan** (`cargo test`: 17 unitarios + 55 de integración), sin warnings.
  - Se actualizaron `.gitignore` (`/target-tambores`, `/*.exe`), `como usar.txt` (`--reléase` → `--release`) y este `RESUMEN.md`.

**Actualización de lanzamiento (`src/launcher.rs` y `src/web_main.rs`):**
- Se reemplazó el lanzador embebido por un **lanzador único autoactualizable** (`smbp-abrir.exe`), sin necesidad de `.bat` ni de crear copias versionadas (`smbp-abrir-tambores*.exe`) tras cada cambio.
- `smbp-abrir.exe` ubica `Cargo.toml` automáticamente, ejecuta `cargo build --release --bin smbp-web` (incremental; instantáneo si no hay cambios, con fallback al binario existente si no está `cargo` y flag opcional `--no-build`) y lanza `target/release/smbp-web.exe` con `--puerto 0`.
- Además de abrir o arrastrar un `.smbp` existente, `smbp-abrir.exe` ahora permite **crear un proyecto `.smbp` nuevo desde cero** (opción `2` o `--nuevo`), pidiendo nombre, ubicación (por defecto `proyectos/`), cantidad de entradas `%I0.x` y salidas `%Q0.x`, generando XML válido compatible con el parser, editor y tambores, y abriéndolo directo en `smbp-web`.
- `smbp-web` ahora imprime el puerto real asignado cuando se usa `--puerto 0`.
- Esto también elimina la duplicación de arranque entre `launcher.rs` y `web_main.rs`.

**Estado dejado para la próxima IA:**
- No se hizo `git commit` ni se borraron archivos del árbol de trabajo (`Ladder-prueba/`, ejecutables viejos en la raíz, `target-tambores/`, `wasm/`). Conviene revisar `git status` con el usuario antes de commitear o limpiar.
- `target/release/smbp-abrir.exe` y `target/release/smbp-web.exe` (y la copia `smbp-abrir.exe` de la raíz) ya quedan compilados con estos cambios; no se recompiló `wasm/pkg/`.
- Siguen pendientes: probar una copia editada en Machine Expert Basic, regenerar instrucciones IL al editar, crear temporizadores/contadores desde el editor y añadir el chequeo de `wasm/` al workflow de GitHub Actions.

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
- Los POU y rungs se ejecutan en orden. Las bobinas de memoria interna escriben al instante; las salidas `%Q` y `%QW` se aplican al final del scan y los contactos leen el estado anterior.
- Elementos soportados: contactos normales, negados y de flanco; bobinas normal, set, reset y negada; comparaciones y operaciones (`:=`, `INC`, `DEC`, `+ - * / MOD`, `AND/OR/XOR`, `ABS`, `SQRT`, desplazamientos); temporizadores TON/TOF/TP; contadores; tambor.
- Las palabras `%MW` se ajustan a 16 bits, `%MD` a 32 y `%MF` usa IEEE-754 de 32 bits. Bits de sistema: `%S0`, `%S1`, `%S13` (primer scan) y los relojes `%S4`, `%S5`, `%S6`, `%S7` como ondas cuadradas.
- Por defecto cada scan avanza 10 ms de tiempo simulado.

### Simulación web (`web.rs` + `src/web/`)

- Un hilo avanza la simulación en **tiempo real** (con velocidades x1, x5, x20 y x100) y otro atiende HTTP. Escucha sólo en `127.0.0.1` y rechaza pedidos cuyo `Host` no sea local.
- Las entradas y salidas digitales se leen de la configuración de hardware del `.smbp`; si no está, se deducen de los rungs.
- **Pulsar**: la entrada vale 1 mientras mantengas el botón apretado. **Fijo**: queda en 1 hasta que destildes la casilla.
- **Enlaces**: una entrada vale 1 si está forzada a mano **o** si alguna salida enlazada a ella vale 1. El enlace tiene un scan de retraso, como un cableado real.
- Los cables se pintan según la energía de su nodo, así se ve hasta dónde llega la energía y dónde se corta.

### Edición (`edit.rs`, ver fase 7)

- La fuente de verdad durante la edición es el **texto XML**: `Live` guarda el XML actual y, tras cada operación, lo vuelve a interpretar y reconstruye el simulador y la página. El historial para deshacer son copias de ese texto.
- Los rungs se identifican por la posición del POU y del rung en el XML, que coincide con el orden en que se leen.
- Un elemento se busca por la celda que cubre (los bloques anchos o altos cubren varias celdas), y el conector vertical se aplica en la columna de salida del elemento.

## 5. Errores encontrados y cómo se resolvieron

| Qué pasó | Causa | Solución |
|---|---|---|
| El validador marcaba conexiones sin cerrar en contadores y tambor. | Se supónía que `Left`/`Right` de un bloque se referían al pin de la primera fila. En realidad significan «algún pin de entrada/salida está conectado» (el tambor se alimenta por `U`, fila 1). | El validador y el dibujo ahora revisan cada pin por su fila. |
| Dos rungs `MULTIFB` mostraban «Conexiones sin cerrar» (`%TM4` y `%TM6`). | En esos rungs el temporizador viene con `Left` y sin `Right`, aunque su salida `Q` está cableada. El validador exigía el `Right`. | Un bloque alimenta por sus pines de salida aunque no traiga `Right`. Hay tests de regresión. Los avisos ahora dicen fila y columna. |
| El primer guion de prueba del simulador no activaba `%TM0`. | No era un error del simulador: otro rung escribe `%M22` en cada scan y pisaba la entrada forzada. | Se usó `%M5`, que sólo cambia por sus propias condiciones. |
| Un HTML viejo seguía mostrando un aviso ya corregido. | El `.html` es un archivo estático: no cambia al actualizar el programa. | Hay que volver a generarlo con `smbp-view` después de actualizar. |
| El usuario generó el HTML y no podía simular ni veía un botón para hacerlo. | Usó `smbp-view`, que sólo dibuja. La simulación es de `smbp-web`. | Se le indicó ejecutar `cargo run --release --bin smbp-web -- "ruta\proyecto.smbp"` en la carpeta del repo (con `--puerto N` si el 8080 está ocupado). `smbp-view` ya avisa que no simula (fase 8). |
| El deslizador analógico llegaba a 10000 aunque el módulo estaba configurado de 0 a 1000. | El rango estaba fijo en el código. | Se lee el mínimo y máximo del `.smbp` (ver fase 6). |
| Al editar, «poner un contacto sobre un cable» daba error de celda ocupada. | El test asumía que no se podía; pero reemplazar el elemento de la misma celda es el flujo normal. | Se reemplaza el elemento ancla de la celda y se conservan sus conectores verticales; sólo se rechaza pisar un elemento vecino. |

## 6. Qué está verificado

- **46 tests automáticos** pasaron (`cargo test`) hasta la fase 4: lector, validación de grilla, dibujo, memoria, expresiones, bloques, simulación (enclavamiento, TON, contador, comparación/operación, flanco), guion, API web, enlaces y un servidor real por socket. GitHub Actions los corre en cada cambio.
- Los **3 tests de la fase 5** (`tests/elementos_extra.rs`) se compilaron y pasaron en la fase 6. Con las pruebas analógicas, las de edición y el test de la fase 8, `cargo test` sumaba **62 tests**; tras los cambios previos a la fase 9 y los tests de regresión agregados en la fase 9, `cargo test` pasa **72 tests** en verde (17 unitarios + 55 de integración) sin warnings.
- Contra **dos proyectos reales** (37 rungs en total) todas las conexiones cierran y el dibujo coincide con la lista de instrucciones de cada rung. Otro proyecto del usuario (control de bombas de agua, 7 POU y 30 rungs) y uno de un amigo también se abrieron correctamente en su computadora.
- La página en vivo se probó en un navegador real: pulsar mientras se mantiene, fijo, enlaces y coloreado de cables, sin errores de consola. El usuario confirmó que anda con su proyecto de bombeo con variador (14 entradas y 10 salidas digitales) y con el rango de las analógicas.
- La **edición** se probó con tests y en un navegador real sobre un proyecto mínimo armado a mano.

## 7. Límites conocidos y pendientes

- **No se comparó contra el simulador oficial ni contra un controlador real.** Todo se verificó con los archivos de ejemplo y con tests propios; conviene contrastar proyectos importantes con Machine Expert Basic.
- **Lo editado no se abrió todavía en Machine Expert Basic.** No se sabe si lo acepta sin quejas. Dos riesgos concretos: (1) las **instrucciones IL** de cada rung no se recalculan, así que un rung editado puede quedar con IL que no corresponde al dibujo; (2) los elementos nuevos copian el formato de otro del mismo tipo, pero si no hay ninguno se arma un formato mínimo (campos `ElementType`, `Descriptor`, `Comment`, `Symbol`, `Row`, `Column`, `ChosenConnection`) que podría faltarle datos que la herramienta oficial espera. También es una suposición que el elemento auxiliar `VerticalLine` sin `Left` sea válido. Por eso conviene **guardar una copia, no sobre el original**, y abrirla en Machine Expert Basic para comprobarla.
- El editor crea y configura tambores `%DRn`: hasta 8 pasos y 16 bits con marcas `%M` o salidas `%Q`. La secuencia 0 corresponde al paso 1. Temporizadores y contadores aún no se pueden crear desde el editor.
- No se mueven elementos (se borra y se vuelve a colocar), no hay copiar y pegar ni edición de comentarios y símbolos, y no se editan la configuración de hardware ni las E/S.
- La edición sólo está disponible si el `.smbp` es UTF-8 (con o sin BOM); un UTF-16 se puede simular pero no editar.
- Tipos de elemento nunca vistos en archivos reales: `FallingEdge` y `NegatedCoil` ya se interpretan y simulan (con fixtures mínimos), pero falta confirmar su XML con un proyecto real. Otros bloques de la M221 (PID, registros de desplazamiento, etc.) y las subrutinas se muestran como «tipo desconocido» y el simulador avisa que no los soporta.
- Fuera del alcance actual: simulación de contadores rápidos `%HSC`, PWM/PLS y mensajes `%MSG`.
- Los reales `%MF` ahora se pueden leer, escribir y usar en operaciones/comparaciones; se almacenan como `f32` IEEE-754. Los guiones aceptan `set`, `print`, `expect` y `dump` para estos operandos.
- `smbp-view --guion archivo.txt` ejecuta un guion y colorea los elementos con energía en el último scan. Es una instantánea para inspección; la interacción en vivo sigue en `smbp-web`.
- Las entradas analógicas tienen deslizador con el rango mínimo–máximo del `.smbp`; los módulos configurados como 0–5 V o 0–10 V muestran también el voltaje calculado. Se pueden enlazar salidas `%QW` con entradas `%IW` y escalar al rango configurado; el ajuste manual de la entrada tiene prioridad.
- Si el `.smbp` fuera un ZIP en vez de XML plano, el lector avisa pero todavía no lo abre.
- WebAssembly ya tiene un paquete con parser, renderer y simulador para navegador (`wasm/`); la vista autónoma de `smbp-view` aún muestra energía sólo como instantánea de un guion.

## 8. Próximos pasos sugeridos (ordenados)

Pensados para una sesión que **sí pueda compilar** (`cargo build && cargo test`) antes de subir nada. Si varios archivos dependen entre sí, subirlos **en un solo commit**.

1. **Abrir en Machine Expert Basic una copia editada** (por ejemplo, el proyecto de bombeo con un contacto agregado) y anotar si la acepta y qué dice. Según el resultado: regenerar las instrucciones IL del rung editado, o ajustar el formato de los elementos nuevos.
2. Crear temporizadores y contadores desde la edición.
3. **Mover elementos** y copiar/pegar; editar símbolos y comentarios.
4. ~~Que `smbp-view` avise que no simula ni edita~~ (hecho en la fase 8).
5. Mirar el resultado de GitHub Actions del último commit.
6. **Abrir `.smbp` en formato ZIP** (hoy el lector sólo avisa).
7. Conseguir un `.smbp` real que use `FallingEdge`/`NegatedCoil` para confirmar su XML.

La simulación ahora aplica las salidas `%Q` y `%QW` al final de cada scan. `smbp-view --guion` muestra una instantánea de energía, no un control interactivo. El paquete WebAssembly tiene una interfaz propia en `wasm/`; integrarlo dentro del HTML de `smbp-view`, crear proyectos `.smbp` desde cero y soportar subrutinas u otros bloques sin ejemplos reales siguen pendientes. La simulación de `%HSC`, PWM/PLS y `%MSG` queda fuera del alcance actual.

## 9. Mapa de archivos

```
src/model.rs      modelo de datos, geometría y validación de la grilla
src/parser.rs     XML -> modelo (acepta BOM UTF-8 y UTF-16)
src/render.rs     un rung -> SVG
src/html.rs       proyecto completo -> HTML autocontenido
src/main.rs       programa smbp-view
src/memory.rs     operandos (%I, %M, %MW, %MF, %TM0.V...) y memoria
src/expr.rs       expresiones de Comparison / Operation
src/blocks.rs     temporizador, contador y tambor
src/sim.rs        motor de scan
src/script.rs     guion de texto para el simulador
src/sim_main.rs   programa smbp-sim
src/edit.rs       edición del ladder sobre el texto XML original
src/web.rs        servidor local, estado en vivo, edición y guardado
src/web/          página en vivo (live.js, live.css)
wasm/             parser, renderer y simulador para el navegador
src/web_main.rs   programa smbp-web
tests/            tests de lectura, simulación, bloques MULTIFB, web, edición y elementos extra
examples/         guion de ejemplo para smbp-sim
.github/          integración continua (cargo test)
```
