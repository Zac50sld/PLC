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
    assert!(c(10).unwrap_err().contains("ocupada"), "en col 10 se corre a 9–10 y choca con la bobina");
    // En una fila libre, colocar Expr en col 10 lo corre a 9–10 y lo crea como Operation; antes, Comparison.
    let op_end = apply(&x, &Op::Place {
        pou: 0, rung: 0, row: 1, col: 10, kind: "Expr".into(), descriptor: None, expression: None,
    }).unwrap();
    let op_el = elementos(&op_end).into_iter().find(|e| e.row == 1).unwrap();
    assert_eq!((op_el.kind, op_el.col), (ElementKind::Operation, 9));
    let cmp_mid = apply(&x, &Op::Place {
        pou: 0, rung: 0, row: 1, col: 4, kind: "Expr".into(), descriptor: None, expression: None,
    }).unwrap();
    let cmp_el = elementos(&cmp_mid).into_iter().find(|e| e.row == 1).unwrap();
    assert_eq!((cmp_el.kind, cmp_el.col), (ElementKind::Comparison, 4));
    assert!(place(&x, 1, 0, "Timer", "%TM1").is_ok(), "el temporizador ya se puede crear");
    // Ahora se puede colocar primero el bloque sin dirección ni expresión y completarlo después.
    let vacio = place(&x, 1, 0, "NormalContact", "").unwrap();
    assert!(elementos(&vacio).iter().find(|e| e.row == 1).unwrap().descriptor.is_none());
    let cmp_vacia = apply(&x, &Op::Place {
        pou: 0, rung: 0, row: 1, col: 0, kind: "Comparison".into(), descriptor: None, expression: None,
    }).unwrap();
    assert!(elementos(&cmp_vacia).iter().find(|e| e.row == 1).unwrap().expression.is_none());

    // Normaliza minúsculas y agrega '%' si falta.
    let norm = place(&x, 1, 0, "NormalContact", "i0.2").unwrap();
    assert_eq!(elementos(&norm).iter().find(|e| e.row == 1).unwrap().descriptor.as_deref(), Some("%I0.2"));
    let norm_coil = place(&x, 1, 10, "Coil", "q0.3").unwrap();
    assert_eq!(elementos(&norm_coil).iter().find(|e| e.row == 1).unwrap().descriptor.as_deref(), Some("%Q0.3"));

    // Una bobina nunca puede llevar una entrada %I.
    assert!(place(&x, 1, 10, "Coil", "%I0.1").is_err());
    assert!(place(&x, 1, 10, "SetCoil", "i0.0").is_err());
    assert!(apply(&x, &Op::Set {
        pou: 0, rung: 0, row: 0, col: 10,
        descriptor: Some("%i0.1".into()), expression: None, left: None, right: None,
    }).is_err());

    // Poner un contacto sobre una celda con cable lo reemplaza.
    let y = place(&x, 0, 3, "NegatedContact", "%I0.7").unwrap();
    let e = elementos(&y);
    assert_eq!(e.iter().filter(|e| e.row == 0 && e.col == 3).count(), 1);
    assert_eq!(e.iter().find(|e| e.col == 3).unwrap().kind, ElementKind::NegatedContact);
    assert_eq!(e.len(), 11);
}

#[test]
fn cablear_horizontal_y_vertical_en_una_sola_operacion() {
    use smbp::edit::WireSeg;
    let empty = "<ProjectDescriptor><Name>t</Name><SoftwareConfiguration><Pous><ProgramOrganizationUnits>\
         <Name>P</Name><Rungs><RungEntity><LadderElements />\
         <InstructionLines /><Name /></RungEntity></Rungs></ProgramOrganizationUnits></Pous>\
         <Timers /><Counters /><Drums /></SoftwareConfiguration></ProjectDescriptor>";
    let with_el = place(empty, 0, 0, "NormalContact", "i0.0").unwrap();
    let with_el = place(&with_el, 0, 4, "Coil", "q0.0").unwrap();
    let with_el = place(&with_el, 1, 0, "NormalContact", "i0.1").unwrap();
    let wired = apply(&with_el, &Op::Wire {
        pou: 0,
        rung: 0,
        segs: vec![
            WireSeg::H { row: 0, col: 0, left: false, right: true },
            WireSeg::H { row: 0, col: 1, left: true, right: true },
            WireSeg::H { row: 0, col: 2, left: true, right: true },
            WireSeg::H { row: 0, col: 3, left: true, right: true },
            WireSeg::H { row: 0, col: 4, left: true, right: false },
            WireSeg::V { row: 0, col: 0 },
        ],
    }).unwrap();
    let els = elementos(&wired);
    assert_eq!(els.iter().filter(|e| e.kind == ElementKind::Line).count(), 3);
    assert!(els.iter().find(|e| e.row == 0 && e.col == 0).unwrap().conn.down);
    assert!(els.iter().find(|e| e.row == 1 && e.col == 0).unwrap().conn.up);
    assert!(parse_str(&wired).unwrap().all_issues().is_empty());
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
    assert_eq!(l.handle("/api/edit", "op=place&pou=0&rung=0&row=1&col=1&kind=Inventado").status, 400);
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

#[test]
fn configurar_tambor_sin_pou_y_validar_expresiones() {
    use smbp::web::Live;
    let x = xml();
    let dir = std::env::temp_dir().join(format!("smbp_drum_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("proy.smbp");
    std::fs::write(&path, &x).unwrap();

    let mut l = Live::new(parse_str(&x).unwrap(), "proy.smbp", Some(&x));
    l.enable_edit(x, path, false);

    // Expresión inválida se rechaza al colocar.
    let bad = l.handle(
        "/api/edit",
        "op=place&pou=0&rung=0&row=1&col=0&kind=Comparison&expr=1%20%2B",
    );
    assert_eq!(bad.status, 400);

    // drum_config funciona sin el parámetro `pou`.
    let res = l.handle(
        "/api/edit",
        "op=drum_config&addr=%25DR0&steps=2&output0=%25M1&b0s1=1",
    );
    assert_eq!(res.status, 200, "{}", res.body);
    assert!(l.state_json().contains("\"dr\":[[\"%DR0\",0,2,0]]"), "{}", l.state_json());
    std::fs::remove_dir_all(&dir).ok();
}
