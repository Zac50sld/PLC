use smbp::edit::{apply, Op};
use smbp::{parse_str, Simulator};

fn place(xml: &str, rung: usize, col: usize, kind: &str, addr: &str) -> String {
    apply(xml, &Op::Place { pou: 0, rung, row: 0, col, kind: kind.into(), descriptor: Some(addr.into()), expression: None }).unwrap()
}

/// Proyecto sin secciones de temporizadores ni contadores, con un rung vacío.
fn vacio() -> String {
    "<ProjectDescriptor><SoftwareConfiguration><Pous><ProgramOrganizationUnits><Rungs><RungEntity><LadderElements></LadderElements></RungEntity></Rungs></ProgramOrganizationUnits></Pous></SoftwareConfiguration></ProjectDescriptor>".into()
}

fn armar(kind: &str, addr: &str, pin_col: usize) -> String {
    let mut x = place(&vacio(), 0, 0, "NormalContact", "%I0.0");
    for c in 1..pin_col {
        x = place(&x, 0, c, "Line", "");
    }
    x = place(&x, 0, pin_col, kind, addr);
    for c in pin_col + 2..10 {
        x = place(&x, 0, c, "Line", "");
    }
    place(&x, 0, 10, "Coil", "%Q0.0")
}

#[test]
fn temporizador_creado_y_configurado() {
    let x = armar("Timer", "%TM0", 1);
    // En el contador, CU está en la fila 2; acá alcanza con IN en la fila 0.
    let x = apply(&x, &Op::ConfigureBlock { address: "%TM0".into(), preset: 2, base: "OneHundredMilliSeconds".into(), kind: "TON".into() }).unwrap();
    let mut s = Simulator::new(parse_str(&x).unwrap());
    s.write("%I0.0", 1).unwrap();
    s.scan();
    assert!(!s.bit("%Q0.0"));
    for _ in 0..100 {
        s.scan();
    }
    assert!(s.bit("%Q0.0"));
}

#[test]
fn contador_creado_y_configurado() {
    let mut x = place(&vacio(), 0, 2, "Counter", "%C3");
    x = apply(&x, &Op::ConfigureBlock { address: "%C3".into(), preset: 2, base: String::new(), kind: String::new() }).unwrap();
    // Contacto y cables hasta el pin CU (fila 2).
    for (col, kind, addr) in [(0, "NormalContact", "%I0.0"), (1, "Line", "")] {
        x = apply(&x, &Op::Place { pou: 0, rung: 0, row: 2, col, kind: kind.into(), descriptor: Some(addr.into()), expression: None }).unwrap();
    }
    let p = parse_str(&x).unwrap();
    assert_eq!(p.counter("%C3").unwrap().preset, Some(2));
    let mut s = Simulator::new(p);
    for _ in 0..2 {
        s.write("%I0.0", 1).unwrap();
        s.scan();
        s.write("%I0.0", 0).unwrap();
        s.scan();
    }
    assert_eq!(s.counter_state("%C3").unwrap().value, 2);
    assert!(s.counter_state("%C3").unwrap().d);
}

#[test]
fn rechaza_direcciones_y_presets_invalidos() {
    let bad = Op::Place { pou: 0, rung: 0, row: 0, col: 0, kind: "Timer".into(), descriptor: Some("%C0".into()), expression: None };
    assert!(apply(&vacio(), &bad).is_err());
    assert!(apply(&vacio(), &Op::ConfigureBlock { address: "%C0".into(), preset: 10000, base: String::new(), kind: String::new() }).is_err());
}

#[test]
fn reconfigura_el_proyecto_de_ejemplo_sin_duplicar() {
    let x = std::fs::read_to_string("Ladder-prueba/test.smbp").unwrap();
    let x = x.trim_start_matches('\u{feff}');
    let y = apply(x, &Op::ConfigureBlock { address: "%TM0".into(), preset: 7, base: "OneSecond".into(), kind: "TOF".into() }).unwrap();
    let (a, b) = (parse_str(x).unwrap(), parse_str(&y).unwrap());
    assert_eq!(a.timers.len(), b.timers.len());
    assert_eq!(b.timer("%TM0").unwrap().preset, Some(7));
    assert_eq!(b.timer("%TM0").unwrap().kind, "TOF");
}
