use smbp::edit::{apply, Op};
use smbp::*;

fn ent(kind: &str, row: usize, col: usize, conn: &str, desc: Option<&str>) -> String {
    let d = desc.map(|d| format!("<Descriptor>{d}</Descriptor>")).unwrap_or_default();
    format!(
        "<LadderEntity><ElementType>{kind}</ElementType>{d}<Symbol>VIEJO</Symbol><Row>{row}</Row><Column>{col}</Column>\
         <ChosenConnection>{conn}</ChosenConnection></LadderEntity>"
    )
}

/// %I0.0 -> %Q0.0 en una fila; con hardware, un temporizador y datos que no se deben tocar.
fn xml() -> String {
    let mut e = ent("NormalContact", 0, 0, "Left, Right", Some("%I0.0"));
    for c in 1..=9 {
        e += &ent("Line", 0, c, "Left, Right", None);
    }
    e += &ent("Coil", 0, 10, "Left", Some("%Q0.0"));
    format!(
        "<ProjectDescriptor><Name>t</Name><SoftwareConfiguration><Pous><ProgramOrganizationUnits>\
         <Name>P</Name><Rungs><RungEntity><LadderElements>{e}</LadderElements>\
         <InstructionLines><InstructionLineEntity><InstructionLine>LD %I0.0</InstructionLine></InstructionLineEntity></InstructionLines>\
         <Name>R0</Name></RungEntity></Rungs></ProgramOrganizationUnits></Pous>\
         <Timers><TimerTM><Address>%TM0</Address><Preset>5</Preset></TimerTM></Timers></SoftwareConfiguration>\
         <HardwareConfiguration><Plc><Cpu>DATO-INTOCABLE</Cpu></Plc></HardwareConfiguration></ProjectDescriptor>"
    )
}

fn place(x: &str, row: usize, col: usize, kind: &str, d: &str) -> Result<String, String> {
    apply(x, &Op::Place {
        pou: 0, rung: 0, row, col,
        kind: kind.into(),
        descriptor: Some(d.into()),
        expression: None,
    })
}

fn elementos(x: &str) -> Vec<Element> {
    parse_str(x).unwrap().pous[0].rungs[0].elements.clone()
}

fn corre(x: &str, entradas: &[&str]) -> bool {
    let mut s = Simulator::new(parse_str(x).unwrap());
    for e in entradas {
        s.write(e, 1).unwrap();
    }
    s.scan();
    s.scan();
    s.bit("%Q0.0")
}

#[test]
fn crear_un_contacto_no_toca_el_resto() {
    let x = xml();
    let y = place(&x, 1, 0, "NormalContact", "%I0.1").unwrap();
    assert!(y.contains("DATO-INTOCABLE") && y.contains("<InstructionLine>LD %I0.0</InstructionLine>"));
    assert!(y.ends_with(x.split("</Rungs>").nth(1).unwrap()));
    let e = elementos(&y);
    assert_eq!(e.len(), 12);
    let n = e.iter().find(|e| e.row == 1).unwrap();
    assert_eq!((n.col, n.descriptor.as_deref()), (0, Some("%I0.1")));
    assert!(n.symbol.is_none(), "el símbolo copiado de la plantilla se limpia");
}

#[test]
fn crear_valida_celdas_y_tipos() {
    let x = xml();
    // Un bloque de 2 columnas que pisaría la bobina de la columna 10.
    let c = |col: usize| apply(&x, &Op::Place {
        pou: 0, rung: 0, row: 0, col, kind: "Comparison".into(),
        descriptor: None, expression: Some("%MW0 > 5".into()),
    });
    assert!(c(9).unwrap_err().contains("ocupada"));
    assert!(c(10).unwrap_err().contains("no entra"));
    assert!(place(&x, 1, 0, "Magia", "%TM1").is_err(), "tipo que no se puede crear");
    assert!(place(&x, 1, 0, "NormalContact", "").is_err(), "falta la dirección");
    assert!(apply(&x, &Op::Place {
        pou: 0, rung: 0, row: 1, col: 0, kind: "Comparison".into(), descriptor: None, expression: None,
    }).is_err(), "falta la expresión");
    // Poner un contacto sobre una celda con cable lo reemplaza.
    let y = place(&x, 0, 3, "NegatedContact", "%I0.7").unwrap();
    let e = elementos(&y);
    assert_eq!(e.iter().filter(|e| e.row == 0 && e.col == 3).count(), 1);
    assert_eq!(e.iter().find(|e| e.col == 3).unwrap().kind, ElementKind::NegatedContact);
    assert_eq!(e.len(), 11);
}

#[test]
fn borrar_un_elemento() {
    let y = apply(&xml(), &Op::Delete { pou: 0, rung: 0, row: 0, col: 4 }).unwrap();
    assert_eq!(elementos(&y).len(), 10);
    assert!(!corre(&y, &["%I0.0"]), "con el cable cortado la bobina no se activa");
    assert!(corre(&xml(), &["%I0.0"]));
    assert!(apply(&xml(), &Op::Delete { pou: 0, rung: 0, row: 5, col: 5 }).is_err());
}

#[test]
fn conector_vertical_arma_un_paralelo() {
    let y = place(&xml(), 1, 0, "NormalContact", "%I0.1").unwrap();
    // Sin conector el contacto de abajo no hace nada (y su salida queda colgando).
    assert!(!corre(&y, &["%I0.1"]));
    let z = apply(&y, &Op::VLink { pou: 0, rung: 0, row: 0, col: 0 }).unwrap();
    assert!(corre(&z, &["%I0.1"]), "%I0.1 en paralelo con %I0.0");
    assert!(corre(&z, &["%I0.0"]));
    assert!(!corre(&z, &[]));
    assert!(parse_str(&z).unwrap().all_issues().is_empty(), "{:?}", parse_str(&z).unwrap().all_issues());
    // Alternar de nuevo lo quita.
    let w = apply(&z, &Op::VLink { pou: 0, rung: 0, row: 0, col: 0 }).unwrap();
    assert!(!corre(&w, &["%I0.1"]));
}

#[test]
fn conector_vertical_crea_nodos_en_celdas_vacias() {
    let y = apply(&xml(), &Op::VLink { pou: 0, rung: 0, row: 0, col: 4 }).unwrap();
    let e = elementos(&y);
    let v = e.iter().find(|e| e.kind == ElementKind::VerticalLine).unwrap();
    assert_eq!((v.row, v.col, v.conn.up), (1, 4, true));
    assert!(e.iter().find(|e| e.row == 0 && e.col == 4).unwrap().conn.down);
    // Quitarlo borra el nodo auxiliar.
    let w = apply(&y, &Op::VLink { pou: 0, rung: 0, row: 0, col: 4 }).unwrap();
    assert_eq!(elementos(&w).len(), 11);
}

#[test]
fn borrar_un_elemento_con_conector_limpia_el_otro_extremo() {
    let y = place(&xml(), 1, 0, "NormalContact", "%I0.1").unwrap();
    let z = apply(&y, &Op::VLink { pou: 0, rung: 0, row: 0, col: 0 }).unwrap();
    let w = apply(&z, &Op::Delete { pou: 0, rung: 0, row: 1, col: 0 }).unwrap();
    assert!(!elementos(&w).iter().find(|e| e.row == 0 && e.col == 0).unwrap().conn.down);
}

#[test]
fn cambiar_operando_expresion_y_conexiones() {
    let y = apply(&xml(), &Op::Set {
        pou: 0, rung: 0, row: 0, col: 0,
        descriptor: Some("%I0.9".into()), expression: None, left: None, right: Some(false),
    }).unwrap();
    let e = elementos(&y).into_iter().find(|e| e.col == 0).unwrap();
    assert_eq!(e.descriptor.as_deref(), Some("%I0.9"));
    assert!(!e.conn.right && e.conn.left);
    assert!(e.symbol.is_none());

    // Una comparación en una fila libre, con expresión.
    let w = apply(&xml(), &Op::Place {
        pou: 0, rung: 0, row: 1, col: 0, kind: "Comparison".into(),
        descriptor: None, expression: Some("%MW0 > 5".into()),
    }).unwrap();
    let e = elementos(&w).into_iter().find(|e| e.row == 1).unwrap();
    assert_eq!(e.expression.as_deref(), Some("%MW0 > 5"));
    let w = apply(&w, &Op::Set {
        pou: 0, rung: 0, row: 1, col: 1, descriptor: None,
        expression: Some("%MW1 < 3".into()), left: None, right: None,
    }).unwrap();
    assert_eq!(elementos(&w).into_iter().find(|e| e.row == 1).unwrap().expression.as_deref(), Some("%MW1 < 3"));
}

#[test]
fn agregar_y_borrar_rungs() {
    let y = apply(&xml(), &Op::AddRung { pou: 0 }).unwrap();
    let p = parse_str(&y).unwrap();
    assert_eq!(p.pous[0].rungs.len(), 2);
    assert!(p.pous[0].rungs[1].elements.is_empty() && p.pous[0].rungs[1].il.is_empty());
    let z = place_in(&y, 1);
    assert_eq!(parse_str(&z).unwrap().pous[0].rungs[1].elements.len(), 1);
    let w = apply(&z, &Op::DelRung { pou: 0, rung: 1 }).unwrap();
    assert_eq!(parse_str(&w).unwrap().pous[0].rungs.len(), 1);
    assert!(w.contains("DATO-INTOCABLE"));
}

fn place_in(x: &str, rung: usize) -> String {
    apply(x, &Op::Place {
        pou: 0, rung, row: 0, col: 0, kind: "Coil".into(),
        descriptor: Some("%M7".into()), expression: None,
    }).unwrap()
}

#[test]
fn escapa_caracteres_especiales() {
    let y = place(&xml(), 1, 0, "NormalContact", "%MW0<5&").unwrap();
    assert!(y.contains("%MW0&lt;5&amp;"));
    let e = elementos(&y);
    assert_eq!(e.iter().find(|e| e.row == 1).unwrap().descriptor.as_deref(), Some("%MW0<5&"));
}

#[test]
fn servidor_edita_simula_deshace_y_guarda() {
    use smbp::web::Live;
    let x = xml();
    let dir = std::env::temp_dir().join(format!("smbp_edicion_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("proy.smbp");
    std::fs::write(&path, &x).unwrap();

    let mut l = Live::new(parse_str(&x).unwrap(), "proy.smbp", Some(&x));
    // Sin habilitar, no se puede editar.
    assert_eq!(l.handle("/api/edit", "op=addrung&pou=0").status, 400);
    l.enable_edit(x.clone(), path.clone(), false);

    let info = l.handle("/api/info", "").body;
    assert!(info.contains("\"edit\":true") && info.contains("\"layout\":{\"0-0\":[[0,0,\"NormalContact\",\"%I0.0\""), "{info}");

    // Contacto en paralelo + conector vertical.
    let r = l.handle("/api/edit", "op=place&pou=0&rung=0&row=1&col=0&kind=NormalContact&desc=%25I0.1");
    assert_eq!(r.status, 200, "{}", r.body);
    assert_eq!(l.handle("/api/edit", "op=vlink&pou=0&rung=0&row=0&col=0").status, 200);
    assert!(l.state_json().contains("\"rev\":2,\"dirty\":true"));
    l.handle("/api/set", "a=%25I0.1&v=1");
    l.advance(100.0);
    assert!(l.sim().bit("%Q0.0"), "el paralelo recién dibujado ya simula");

    // Errores claros.
    let e = l.handle("/api/edit", "op=place&pou=0&rung=0&row=0&col=9&kind=Comparison&expr=%25MW0%20%3E%205");
    assert_eq!(e.status, 400);
    assert!(e.body.contains("ocupada"), "{}", e.body);
    assert_eq!(l.handle("/api/edit", "op=place&pou=0&rung=0&row=1&col=1&kind=Magia").status, 400);
    assert_eq!(l.handle("/api/edit", "op=volar&pou=0").status, 400);

    // Guardar una copia: no toca el original.
    let s = l.handle("/api/save", "mode=copy");
    assert_eq!(s.status, 200, "{}", s.body);
    let copia = dir.join("proy_editado.smbp");
    let guardado = std::fs::read_to_string(&copia).unwrap();
    assert_eq!(parse_str(&guardado).unwrap().pous[0].rungs[0].elements.len(), 12);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), x);
    assert!(l.state_json().contains("\"dirty\":false"));

    // Deshacer dos veces vuelve al original.
    assert_eq!(l.handle("/api/edit", "op=undo").status, 200);
    assert_eq!(l.handle("/api/edit", "op=undo").status, 200);
    assert_eq!(l.handle("/api/edit", "op=undo").status, 400, "no queda nada para deshacer");
    l.advance(100.0);
    assert!(!l.sim().bit("%Q0.0"));

    // Guardar sobre el original deja una copia de seguridad, con BOM si el original lo tenía.
    assert_eq!(l.handle("/api/edit", "op=addrung&pou=0").status, 200);
    assert_eq!(l.handle("/api/save", "mode=overwrite").status, 200);
    assert_eq!(std::fs::read_to_string(dir.join("proy.smbp.bak")).unwrap(), x);
    assert_eq!(parse_str(&std::fs::read_to_string(&path).unwrap()).unwrap().pous[0].rungs.len(), 2);
    std::fs::remove_dir_all(&dir).ok();
}

// --- bloques de función ----------------------------------------------------

fn sin_config() -> String {
    xml().replace(
        "<Timers><TimerTM><Address>%TM0</Address><Preset>5</Preset></TimerTM></Timers>",
        "",
    )
}

fn colocar(x: &str, kind: &str, row: usize, col: usize, d: Option<&str>) -> Result<String, String> {
    apply(x, &Op::Place {
        pou: 0, rung: 0, row, col,
        kind: kind.into(),
        descriptor: d.map(Into::into),
        expression: None,
    })
}

#[test]
fn temporizador_nuevo_crea_su_configuracion() {
    let x = colocar(&sin_config(), "Timer", 1, 2, None).unwrap();
    let p = parse_str(&x).unwrap();
    let t = p.timer("%TM0").expect("config creada");
    assert_eq!((t.kind.as_str(), t.preset), ("TON", Some(1)));
    let e = elementos(&x).into_iter().find(|e| e.kind == ElementKind::Timer).unwrap();
    assert_eq!((e.row, e.col), (1, 2));
    assert_eq!(e.descriptor.as_deref(), Some("%TM0"));
    assert!(x.contains("DATO-INTOCABLE"));
}

#[test]
fn bloque_existente_no_duplica_la_configuracion() {
    let x = colocar(&xml(), "Timer", 1, 2, Some("%TM0")).unwrap();
    assert_eq!(x.matches("<TimerTM>").count(), 1);
    assert_eq!(parse_str(&x).unwrap().timer("%TM0").unwrap().preset, Some(5));
}

#[test]
fn direcciones_automaticas_y_repetidas() {
    let x = colocar(&xml(), "Timer", 1, 2, None).unwrap();
    // %TM0 ya está configurado y dibujado: el siguiente libre es %TM1.
    let x = colocar(&x, "Timer", 4, 2, None).unwrap();
    assert!(parse_str(&x).unwrap().timer("%TM1").is_some());
    assert!(colocar(&x, "Timer", 8, 2, Some("%TM1")).unwrap_err().contains("ya está dibujado"));
    assert!(colocar(&x, "Timer", 8, 2, Some("%C0")).is_err());
    assert!(colocar(&x, "Drum", 8, 2, Some("%DR8")).is_err());
}

#[test]
fn contador_y_tambor_nuevos() {
    let x = colocar(&sin_config(), "Counter", 1, 2, None).unwrap();
    let x = colocar(&x, "Drum", 6, 2, None).unwrap();
    let p = parse_str(&x).unwrap();
    assert_eq!(p.counter("%C0").unwrap().preset, Some(1));
    assert_eq!(p.drum("%DR0").unwrap().steps_number, Some(2));
    assert!(colocar(&x, "Counter", 3, 2, None).unwrap_err().contains("ocupada"));
}

#[test]
fn configurar_preset_base_y_tipo() {
    let x = colocar(&sin_config(), "Timer", 1, 2, None).unwrap();
    let x = apply(&x, &Op::BlockCfg {
        address: "%TM0".into(), preset: Some(30), base: Some("OneHundredMilliSeconds".into()), ttype: Some("TOF".into()),
    }).unwrap();
    let t = parse_str(&x).unwrap().timer("%TM0").unwrap().clone();
    assert_eq!((t.kind.as_str(), t.preset, t.base.as_deref()), ("TOF", Some(30), Some("OneHundredMilliSeconds")));
    let mal = |preset, base: &str, ty: &str| apply(&x, &Op::BlockCfg {
        address: "%TM0".into(), preset, base: Some(base.into()), ttype: Some(ty.into()),
    });
    assert!(mal(Some(10000), "OneSecond", "TON").is_err());
    assert!(mal(None, "Cualquiera", "TON").is_err());
    assert!(mal(None, "OneSecond", "XX").is_err());
}

#[test]
fn tambor_salidas_y_pasos() {
    let x = colocar(&sin_config(), "Drum", 1, 2, None).unwrap();
    let cfg = |bit, out: Option<&str>, step, on| Op::DrumCfg {
        address: "%DR0".into(), steps: None, bit: Some(bit),
        output: out.map(Into::into), step, on,
    };
    let x = apply(&x, &cfg(0, Some("%M11"), Some(0), Some(true))).unwrap();
    let x = apply(&x, &cfg(0, None, Some(1), Some(true))).unwrap();
    let x = apply(&x, &cfg(3, Some("%Q0.2"), Some(1), Some(true))).unwrap();
    let d = parse_str(&x).unwrap().drum("%DR0").unwrap().clone();
    assert_eq!(d.bits.len(), 2);
    assert_eq!(d.bits[0].output.as_deref(), Some("%M11"));
    assert_eq!(d.bits[0].steps, vec![StepState::On, StepState::On]);
    assert_eq!((d.bits[1].index, d.bits[1].steps.clone()), (3, vec![StepState::Off, StepState::On]));
    // Apagar un paso y cambiar la cantidad de pasos.
    let x = apply(&x, &cfg(0, None, Some(0), Some(false))).unwrap();
    assert_eq!(parse_str(&x).unwrap().drum("%DR0").unwrap().bits[0].steps[0], StepState::Off);
    assert!(apply(&x, &cfg(0, None, Some(5), Some(true))).is_err());
    let x = apply(&x, &Op::DrumCfg { address: "%DR0".into(), steps: Some(4), bit: None, output: None, step: None, on: None }).unwrap();
    assert_eq!(parse_str(&x).unwrap().drum("%DR0").unwrap().steps_number, Some(4));
    assert!(apply(&x, &cfg(0, Some("%I0.0"), None, None)).is_err());
}

#[test]
fn temporizador_nuevo_funciona_en_la_simulacion() {
    // %I0.0 -> [TM0 en las columnas 3-4] -> %Q0.0, con el preset por defecto (1 s).
    let x = sin_config();
    // El cable de la columna 4 queda debajo del bloque y se absorbe solo.
    let x = colocar(&x, "Timer", 0, 3, None).unwrap();
    assert!(elementos(&x).iter().all(|e| !(e.kind == ElementKind::Line && e.col == 4 && e.row == 0)));
    let mut sim = Simulator::new(parse_str(&x).unwrap());
    sim.write("%I0.0", 1).unwrap();
    sim.run_ms(500);
    assert!(!sim.bit("%Q0.0"), "todavía no cumplió el preset");
    sim.run_ms(700);
    assert!(sim.bit("%Q0.0"), "pasó 1 s: Q enciende la bobina");
}
