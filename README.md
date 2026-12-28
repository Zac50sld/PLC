# PLC — lector, visualizador y simulador de ladder `.smbp`

Programa en **Rust** que lee proyectos de **Machine Expert Basic / SoMachine Basic** (`.smbp`, Schneider M221), dibuja cada POU, rung y elemento del ladder en una página HTML y lo **simula** scan a scan, por guion o en vivo en el navegador.

Tres programas sobre el mismo modelo: `smbp-view` (visual), `smbp-sim` (simulación por guion) y `smbp-web` (simulación en vivo con entradas, salidas y enlaces).

👉 Para ver **todo lo que se hizo, cómo funciona y qué falta**, leé [docs/RESUMEN.md](docs/RESUMEN.md).

## Uso

```bash
cargo build --release

# Genera proyecto.html junto al .smbp
./target/release/smbp-view proyecto.smbp

# Elegir el archivo de salida
./target/release/smbp-view proyecto.smbp -o salida.html

# Resumen por consola (POU, rungs, elementos por tipo)
./target/release/smbp-view proyecto.smbp --info

# Genera HTML con la energía del último scan ejecutado por un guion
./target/release/smbp-view proyecto.smbp --guion examples/bomba1.txt

# Verifica que todas las conexiones de la grilla cierren (código de salida 2 si no)
./target/release/smbp-view proyecto.smbp --check
```

## Abrir un proyecto con doble clic o arrastrar y soltar

Compilá el lanzador una única vez:

```powershell
cargo build --release --bin smbp-abrir
```

La copia lista para usar en la raíz del proyecto es `smbp-abrir.exe` (no hace falta crear un `.bat` ni un ejecutable distinto después de cada cambio). Al abrirlo con doble clic podés elegir entre **abrir un `.smbp` existente** (o arrastrarlo directo) o **crear un proyecto `.smbp` nuevo** (nombre, carpeta, cantidad de entradas/salidas digitales, listo para editar y simular). También podés usar `smbp-abrir.exe --nuevo` o arrastrar un `.smbp` encima del ejecutable.

Cada vez que lo abrís, `smbp-abrir.exe` busca `Cargo.toml`, verifica si hubo cambios en el código, compila automáticamente la última versión de `smbp-web` y la ejecuta en un puerto libre (`--puerto 0`). Podés pasar `--no-build` para saltar la verificación con `cargo`. Dejá la ventana abierta mientras lo usás; cerrarla detiene el servidor.

En Windows, el ejecutable es `target\release\smbp-view.exe` (igual para los otros dos). Si actualizás el programa, volvé a generar el HTML: es un archivo estático.

También se puede usar como librería (`smbp::parse_file`, `smbp::render::render_rung_svg`, `smbp::html::render_project_html`, `smbp::Simulator`, `smbp::web::Live`).

## Qué dibuja

| Elemento XML | Dibujo |
|---|---|
| `NormalContact` / `NegatedContact` | `-\| \|-` / `-\|/\|-` |
| `RisingEdge` / `FallingEdge` | contacto con `P` / `N` |
| `Coil`, `SetCoil`, `ResetCoil`, `NegatedCoil` | `( )`, `(S)`, `(R)`, `(/)` |
| `Timer` (`%TMn`) | bloque `IN` → `Q`, con tipo, preset y base de tiempo |
| `Counter` (`%Cn`) | bloque `R, S, CU, CD` → `E, D, F`, con preset |
| `Drum` (`%DRn`) | bloque `R, U` → `F`; la tabla de pasos queda al final de la página |
| `Comparison` / `Operation` | caja con la expresión (`%MW2 <= 600`, `%MW0 := 5000`) |
| `Line` / `VerticalLine` | cables y uniones (punto donde se juntan 3 ramas o más) |
| cualquier otro tipo | caja punteada con el nombre del tipo (no se pierde nada) |

Cada rung muestra su nombre, comentario, la lista de instrucciones (IL) plegable y, si las hubiera, las conexiones que no cierran (con fila y columna). Al pasar el mouse por un elemento se ve su operando, símbolo y comentario.

## Cómo se interpreta la grilla

Cada rung es una grilla de filas × 11 columnas (columna 0 junto al riel izquierdo, columna 10 para las salidas).

- `Row` / `Column` es la celda **ancla** del elemento. Los bloques y las cajas ocupan más celdas: `Timer` 2×2, `Counter` 2×4, `Drum` 2×2, `Comparison` y `Operation` 2×1.
- `ChosenConnection` marca hacia dónde se conecta el elemento:
  - `Left`: recibe lo que sale de la columna anterior (o el riel si está en la columna 0).
  - `Right`: su salida sigue hacia la columna siguiente.
  - `Up` / `Down`: su **nodo de salida** (el borde derecho) se une con el del elemento de arriba / abajo en la misma columna de salida. Así se arman las ramas en paralelo (OR).
- En un bloque, `Left` / `Right` significan «algún pin de entrada / salida está conectado», no necesariamente el primero, y un bloque puede venir sin `Right` aunque su salida esté cableada (rungs `MULTIFB`). Los pines se leen por fila: el pin `k` está en la fila `Row + k`.

Esto se verificó contra proyectos reales: todas las conexiones cierran (`--check`) y el dibujo coincide con la lista de instrucciones de cada rung.

## Simulación por guion (`smbp-sim`)

```bash
./target/release/smbp-sim proyecto.smbp examples/bomba1.txt --errores
echo "set %MF0 1.25
print %MF0
run 30s
dump" | ./target/release/smbp-sim proyecto.smbp -
```

El guion es texto con comandos: `set %I0.0 1`, `run 2s` (ms, s, min), `scan 3`, `print %TM0.V`, `expect %Q0.0 = 1`, `dump`, `scanms 10`. Sale con código 2 si algún `expect` falla; `--errores` lista operandos o expresiones que no se entendieron.

Cómo ejecuta: cada rung se evalúa como flujo de energía sobre la grilla (izquierda a derecha; las ramas verticales se unen con OR), en el orden de los POU. Las salidas digitales `%Q` y analógicas `%QW` se actualizan al final de cada scan. Incluye contactos normales/negados/de flanco, bobinas normal/set/reset, comparaciones y operaciones (`:=`, `INC`, `DEC`, `+ - * / MOD`, `AND/OR/XOR`, `ABS`, `SQRT`, `SHL/SHR/ROL/ROR`), temporizadores TON/TOF/TP, contadores (`R, S, CU, CD`) y tambor. Palabras `%MW` ajustadas a 16 bits, `%MD` a 32 y reales `%MF` en formato IEEE-754 de 32 bits. Bits de sistema: `%S0/%S1/%S13` (primer scan) y relojes `%S4/%S5/%S6/%S7`.

## Simulación en el navegador (`smbp-web`)

```bash
./target/release/smbp-web proyecto.smbp            # abre http://127.0.0.1:8080/
./target/release/smbp-web proyecto.smbp --puerto 8081 --no-abrir
```

Levanta un servidor local (sin dependencias extra, sólo accesible desde tu computadora) y muestra el ladder en vivo con un panel a la derecha:

- **Entradas**: cada entrada digital tiene un botón **Pulsar** (vale 1 mientras lo mantengas apretado) y una casilla **Fijo** (queda en 1 hasta que la destildes).
- **Salidas**: una luz por cada salida digital.
- **Enlaces salida → entrada**: elegí una salida y una entrada y «Conectar»; por ejemplo, que `%Q0.1` active `%I0.3`. La entrada vale 1 si está forzada a mano o si alguna salida enlazada vale 1 (con un scan de retraso).
- **Enlaces analógicos**: conectá una `%QW` con una `%IW`; el valor se escala al rango configurado de la entrada con un scan de retraso. Si ajustás la entrada manualmente, ese valor tiene prioridad.
- Pausa, reinicio y velocidad (x1, x5, x20, x100); temporizadores y contadores con su valor; memoria en uso.
- Los cables del ladder se pintan de verde según la energía que les llega.

En modo edición se pueden colocar tambores y asignarles una dirección `%DRn`. Sus propiedades permiten configurar de 1 a 8 pasos y los 16 bits de salida: cada bit puede escribir una marca `%M` o salida `%Q` en los pasos seleccionados. La secuencia 0 corresponde al paso 1. Al avanzar el tambor, las marcas se actualizan según el paso activo.

Las entradas y salidas se toman de la configuración de hardware del `.smbp`; si no está, de las que aparecen en los rungs.

## Simulador WebAssembly en el navegador

El paquete `wasm/` permite abrir un `.smbp` directamente en el navegador: seleccioná el archivo, forzá operandos, ejecutá scans y consultá la energía del ladder. El archivo se procesa localmente en el navegador.

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked --bin wasm-bindgen
cargo build --release --manifest-path wasm/Cargo.toml --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir wasm/pkg --out-name smbp_wasm wasm/target/wasm32-unknown-unknown/release/smbp_wasm.wasm
py -m http.server 8000 --directory wasm
```

Después abrí `http://localhost:8000` en el navegador. `wasm/index.html` es la interfaz del simulador; los archivos generados en `wasm/pkg/` no se guardan en Git.

## Estructura

```
src/model.rs    modelo (Project, Pou, Rung, Element), geometría y validación de la grilla
src/parser.rs   XML -> modelo (roxmltree); acepta BOM UTF-8 y UTF-16
src/render.rs   un rung -> SVG
src/html.rs     proyecto completo -> HTML autocontenido (modo claro/oscuro)
src/main.rs     CLI smbp-view
src/memory.rs   operandos (%I, %M, %MW, %TM0.V...) y memoria
src/expr.rs     expresiones de Comparison / Operation
src/blocks.rs   lógica de temporizador, contador y tambor
src/sim.rs      motor de scan
src/script.rs   guion de texto para el simulador
src/sim_main.rs CLI smbp-sim
src/web.rs      servidor local y estado en vivo
src/web/        página en vivo (live.js, live.css)
src/web_main.rs CLI smbp-web
tests/          tests con fixtures mínimos incluidos en el código
docs/           documentación (RESUMEN.md)
```

El crate principal sólo depende de `roxmltree`; el paquete de navegador añade `wasm-bindgen`.

## Pendiente

- Fuera del alcance por ahora: simular `%HSC`, PWM/PLS y `%MSG`. Los reales `%MF` ya se pueden leer, escribir y usar en expresiones. En `smbp-web`, los canales analógicos configurados como 0–5 V o 0–10 V muestran su valor convertido.
- Mostrar la energía en vivo también en las páginas que genera `smbp-view`: `--guion` ya colorea una instantánea del último scan, y `smbp-web` mantiene la simulación interactiva en vivo.
- Subrutinas (`Subroutines`) y otros bloques de la M221 (PID, registros de desplazamiento, etc.): hoy se leen como «tipo desconocido» si aparecen en un rung, pero sólo se verificaron los tipos que hay en los proyectos de ejemplo.
- `FallingEdge` y `NegatedCoil` ya se interpretan y simulan; falta confirmar su formato con un `.smbp` real.
- Integrar el simulador WebAssembly en las páginas HTML autónomas generadas por `smbp-view`; por ahora el simulador WebAssembly tiene una interfaz propia en `wasm/`.
- Crear proyectos `.smbp` desde cero ya está disponible desde `smbp-abrir.exe` (opción `2` o `--nuevo`). La edición de proyectos existentes está disponible en `smbp-web` (modo edición); `smbp-view` y `smbp-sim` siguen siendo de sólo lectura.
