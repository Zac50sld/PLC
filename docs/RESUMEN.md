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

**Lo que NO hace:** no se conecta a un controlador real, y la edición todavía no mueve elementos ni se abrió el resultado en Machine Expert Basic (ver sección 7).

## 2. Cronología

### Fase 1 — Lector y visualizador (2 de diciembre)

1. Se analizaron dos proyectos exportados en XML (un ejemplo con todos los tipos de bloque y un proyecto de bombeo con variador) para entender cómo guarda Machine Expert Basic el ladder.
2. Se escribió el modelo de datos (`model.rs`), el parser XML (`parser.rs`, con la única dependencia `roxmltree`), el dibujo SVG de cada rung (`render.rs`) y la página HTML completa (`html.rs`), más la CLI `smbp-view`.
3. Se dibujó cada rung y se comparó con su lista de instrucciones (IL) para comprobar que el dibujo y la lógica coinciden.

### Fase 2 — Simulador (3 de diciembre)

El trabajo se repartió en dos tandas:

- **Primera tanda** (PR #1, \"Simulador\"): memoria y operandos (`memory.rs`), parser y evaluador de expresiones de `Comparison`/`Operation` (`expr.rs`) y la lógica de temporizadores TON/TOF/TP, contadores y tambor (`blocks.rs`). Esa tanda se cortó antes de subir el motor, y `main` quedó sin compilar porque `lib.rs` declaraba módulos que no existían.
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

### Fase 9 — Crear temporizadores, contadores y tambores (6 de diciembre)

A pedido del usuario. Qué se hizo:

- **Colocar `Timer` (2×2), `Counter` (2×4) y `Drum` (2×2)** desde la lista de bloques del modo edición. Si la dirección queda vacía se asigna la siguiente libre (`%TM0…%TM254`, `%C0…%C254`, `%DR0…%DR7`); una dirección ya dibujada en el programa se rechaza. Los cables horizontales que quedan debajo del bloque se absorben solos (los demás elementos siguen dando «celda ocupada»).
- **Alta en la configuración**: al colocar el bloque se crea su entrada en `Timers` / `Counters` / `Drums` si no existía (TON, preset 1, base 1 s; contador preset 1; tambor de 2 pasos sin salidas). Si el archivo ya trae una entrada del mismo tipo se copia su formato (en el tambor se vacían salidas y pasos marcados).
- **Editar la configuración** (panel «Elemento seleccionado»): temporizador con preset (0–9999), tipo TON/TOF/TP y base; contador con preset (0–65535); tambor con cantidad de pasos (1–16), salida de cada bit (`%Q` o `%M`) y casillas por paso. Operaciones nuevas `Op::BlockCfg` y `Op::DrumCfg`, expuestas como `op=blockcfg` y `op=drumcfg` en `/api/edit`; `/api/info` trae `fb` con la configuración.
- Tests nuevos en `tests/edicion.rs` (7): alta con configuración, sin duplicar, direcciones automáticas y repetidas, contador y tambor, preset/base/tipo con validaciones, salidas y pasos del tambor, y un temporizador recién creado que enciende una bobina en el simulador a 1 s. `cargo test` pasa **69 tests** desde el árbol de trabajo (no se miró GitHub Actions).
- Los cambios se subieron por la rama `fase9-bloques` (4 commits) y se fusionaron a `main` una vez comprobado que compila y pasa los tests, para que `main` no quedara roto a mitad de camino.
- Se probó la API con un servidor real (`smbp-web`) y `live.js` pasa `node --check`, pero **la interfaz nueva no se probó en un navegador**.
- **Sin verificar:** que Machine Expert Basic abra un proyecto con estos bloques. Las entradas nuevas usan un formato mínimo cuando el archivo no tiene una del mismo tipo, y los nombres de base de tiempo de 1 ms, 10 ms y 1 min (`OneMilliSecond`, `TenMilliSeconds`, `OneMinute`) están deducidos por analogía con `OneSecond` y `OneHundredMilliSeconds`. Las instrucciones IL del rung siguen sin recalcularse.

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

### Edición (`edit.rs`, ver fase 7)

- La fuente de verdad durante la edición es el **texto XML**: `Live` guarda el XML actual y, tras cada operación, lo vuelve a interpretar y reconstruye el simulador y la página. El historial para deshacer son copias de ese texto.
- Los rungs se identifican por la posición del POU y del rung en el XML, que coincide con el orden en que se leen.
- Un elemento se busca por la celda que cubre (los bloques anchos o altos cubren varias celdas), y el conector vertical se aplica en la columna de salida del elemento.

## 5. Errores encontrados y cómo se resolvieron

| Qué pasó | Causa | Solución |
|---|---|---|
| El validador marcaba conexiones sin cerrar en contadores y tambor. | Se sugería que `Left`/`Right` de un bloque se referían al pin de la primera fila. En realidad significan «algún pin de entrada/salida está conectado» (el tambor se alimenta por `U`, fila 1). | El validador y el dibujo ahora revisan cada pin por su fila. |
| Dos rungs `MULTIFB` mostraban «Conexiones sin cerrar» (`%TM4` y `%TM6`). | En esos rungs el temporizador viene con `Left` y sin `Right`, aunque su salida `Q` está cableada. El validador exigía el `Right`. | Un bloque alimenta por sus pines de salida aunque no traiga `Right`. Hay tests de regresión. Los avisos ahora dicen fila y columna. |
| El primer guion de prueba del simulador no activaba `%TM0`. | No era un error del simulador: otro rung escribe `%M22` en cada scan y pisaba la entrada forzada. | Se usó `%M5`, que sólo cambia por sus propias condiciones. |
| Un HTML viejo seguía mostrando un aviso ya corregido. | El `.html` es un archivo estático: no cambia al actualizar el programa. | Hay que volver a generarlo con `smbp-view` después de actualizar. |
| El usuario generó el HTML y no podía simular ni veía un botón para hacerlo. | Usó `smbp-view`, que sólo dibuja. La simulación es de `smbp-web`. | Se le indicó ejecutar `cargo run --release --bin smbp-web -- \"ruta\\proyecto.smbp\"` en la carpeta del repo (con `--puerto N` si el 8080 está ocupado). `smbp-view` ya avisa que no simula (fase 8). |
| El deslizador analógico llegaba a 10000 aunque el módulo estaba configurado de 0 a 1000. | El rango estaba fijo en el código. | Se lee el mínimo y máximo del `.smbp` (ver fase 6). |
| Al editar, «poner un contacto sobre un cable» rompía con celda ocupada. | El test asumía que no se podía; pero reemplazar el elemento de la misma celda es el flujo normal. | Se reemplaza el elemento ancla de la celda y se conservan sus conectores verticales; sólo se rechaza pisar un elemento vecino. |

## 6. Qué está verificado

- **46 tests automáticos** pasaron (`cargo test`) hasta la fase 4: lector, validación de grilla, dibujo, memoria, expresiones, bloques, simulación (enclavamiento, TON, contador, comparación/operación, flanco), guion, API web, enlaces y un servidor real por socket. GitHub Actions los corre en cada cambio.
- Los **3 tests de la fase 5** (`tests/elementos_extra.rs`) se compilaron y pasaron en la fase 6. Con las pruebas analógicas, las de edición y los tests de las fases 8 y 9, `cargo test` suma **69 tests** en verde desde un clon limpio de `main` (a mano, no en GitHub Actions: conviene mirar también el resultado del CI).
- Contra **dos proyectos reales** (37 rungs en total) todas las conexiones cierran y el dibujo coincide con la lista de instrucciones de cada rung. Otro proyecto del usuario (control de bombas de agua, 7 POU y 30 rungs) y uno de un amigo también se abrieron correctamente en su computadora.
- La página en vivo se probó en un navegador real: pulsar mientras se mantiene, fijo, enlaces y coloreado de cables, sin errores de consola. El usuario confirmó que anda con su proyecto de bombeo con variador (14 entradas y 10 salidas digitales) y con el rango de las analógicas.
- La **edición** se probó con tests y en un navegador real sobre un proyecto mínimo armado a mano.

## 7. Límites conocidos y pendientes

- **No se comparó contra el simulador oficial ni contra un controlador real.** Todo se verificó con los archivos de ejemplo y con tests propios; conviene contrastar proyectos importantes con Machine Expert Basic.
- **Lo editado no se abrió todavía en Machine Expert Basic.** No se sabe si lo acepta sin quejas. Dos riesgos concretos: (1) las **instrucciones IL** de cada rung no se recalculan, así que un rung editado puede quedar con IL que no corresponde al dibujo; (2) los elementos nuevos copian el formato de otro del mismo tipo, pero si no hay ninguno se arma un formato mínimo (campos `ElementType`, `Descriptor`, `Comment`, `Symbol`, `Row`, `Column`, `ChosenConnection`) que podría faltarle datos que la herramienta oficial espera. También es una suposición que el elemento auxiliar `VerticalLine` sin `Left` sea válido. Por eso conviene **guardar una copia, no sobre el original**, y abrirla en Machine Expert Basic para comprobarla.
- Temporizadores, contadores y tambores se crean (fase 9) pero, una vez dibujados, **no se pueden mover ni cambiar de dirección**; al borrar el bloque su configuración queda en el proyecto.
- No se mueven elementos (se borra y se vuelve a colocar), no hay copiar y pegar ni edición de comentarios y símbolos, y no se editan la configuración de hardware ni las E/S.
- La edición sólo está disponible si el `.smbp` es UTF-8 (con o sin BOM); un UTF-16 se puede simular pero no editar.
- Tipos de elemento nunca vistos en archivos reales: `FallingEdge` y `NegatedCoil` están previstos por analogía (y tienen tests con fixtures mínimos que pasan, pero no se vieron en un archivo real). Otros bloques de la M221 (PID, registros de desplazamiento, etc.) y las subrutinas se muestran como «tipo desconocido» y el simulador avisa que no los soporta.
- No está simulado: números reales (`%MF`), contadores rápidos `%HSC`, PWM/PLS, mensajes `%MSG`, ni la imagen de E/S al inicio y fin del scan (las salidas se escriben al instante).
- Las entradas analógicas tienen deslizador con el rango mínimo–máximo del `.smbp` (valor crudo), pero **sin conversión a voltios** ni enlace salida analógica → entrada analógica.
- Si el `.smbp` fuera un ZIP en vez de XML plano, el lector avisa pero todavía no lo abre.
- Ideas a futuro: compilar a WebAssembly para usar el lector en el simulador web y mostrar el ladder en vivo también en `smbp-view`.

## 8. Próximos pasos sugeridos (ordenados)

Pensados para una sesión que **sí pueda compilar** (`cargo build && cargo test`) antes de subir nada. Si varios archivos dependen entre sí, subirlos **en un solo commit** (o por una rama y fusionar al final).

1. **Abrir en Machine Expert Basic una copia editada** (por ejemplo, el proyecto de bombeo con un contacto agregado) y anotar si la acepta y qué dice. Según el resultado: regenerar las instrucciones IL del rung editado, o ajustar el formato de los elementos nuevos.
2. ~~Crear temporizadores, contadores y tambores~~ (hecho en la fase 9; falta probar la interfaz en un navegador y abrir el resultado en Machine Expert Basic).
3. **Mover elementos** y copiar/pegar; editar símbolos y comentarios.
4. ~~Que `smbp-view` avise que no simula ni edita~~ (hecho en la fase 8).
5. Mirar el resultado de GitHub Actions del último commit.
6. **Abrir `.smbp` en formato ZIP** (hoy el lector sólo avisa).
7. **Enlace salida analógica → entrada analógica** y, si hace falta, mostrar la conversión a voltios.
8. **Números reales `%MF`** en `memory.rs` y `expr.rs`.
9. Conseguir un `.smbp` real que use `FallingEdge`/`NegatedCoil` para confirmar su XML.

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
src/edit.rs       edición del ladder sobre el texto XML original
src/web.rs        servidor local, estado en vivo, edición y guardado
src/web/          página en vivo (live.js, live.css)
src/web_main.rs   programa smbp-web
tests/            tests de lectura, simulación, bloques MULTIFB, web, edición y elementos extra
examples/         guion de ejemplo para smbp-sim
.github/          integración continua (cargo test)
```
