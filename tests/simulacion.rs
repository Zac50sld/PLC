use smbp::expr::Env;
use smbp::script::{parse_time, run_script};
use smbp::*;

fn ent(kind: &str, row: usize, col: usize, conn: &str, desc: Option<&str>) -> String {
    let d = desc
        .map(|d| format!("<Descriptor>{d}</Descriptor>"))
        .unwrap_or_default();
    format!(
        "<LadderEntity><ElementType>{kind}</ElementType>{d}<Row>{row}</Row><Column>{col}</Column>\
         <ChosenConnection>{conn}</ChosenConnection></LadderEntity>"
    )
}

fn lines(row: usize, from: usize, to: usize) -> String {
    (from..=to).map(|c| ent("Line", row, c, "Left, Right", None)).collect()
}

fn proyecto(elementos: &str, cfg: &str) -> Project {
    let xml = format!(
        "<ProjectDescriptor><Name>t</Name><SoftwareConfiguration><Pous><ProgramOrganizationUnits>\
         <Name>P</Name><Rungs><RungEntity><LadderElements>{elementos}</LadderElements>\
         </RungEntity></Rungs></ProgramOrganizationUnits></Pous>{cfg}</SoftwareConfiguration></ProjectDescriptor>"
    );
    let p = parse_str(&xml).unwrap();
    assert!(p.all_issues().is_empty(), "{:?}", p.all_issues());
    p
}

/// Arranque con enclavamiento: START (%I0.0) o %Q0.0, y no STOP (%I0.1) -> %Q0.0.
fn enclavamiento() -> Project {
    let mut e = ent("NormalContact", 0, 0, "Down, Left, Right", Some("%I0.0"));
    e += &ent("NormalContact", 1, 0, "Up, Left", Some("%Q0.0"));
    e += &ent("NegatedContact", 0, 1, "Left, Right", Some("%I0.1"));
    e += &lines(0, 2, 9);
    e += &ent("Coil", 0, 10, "Left", Some("%Q0.0"));
    proyecto(&e, "")
}

#[test]
fn enclavamiento_arranca_retiene_y_para() {
    let mut s = Simulator::new(enclavamiento());
    s.scan();
    assert!(!s.bit("%Q0.0"));
    s.write("%I0.0", 1).unwrap();
    s.scan();
    assert!(s.bit("%Q0.0"));
    s.write("%I0.0", 0).unwrap();
    s.scan_n(3);
    assert!(s.bit("%Q0.0"), "se mantiene por la rama paralela");
    s.write("%I0.1", 1).unwrap();
    s.scan();
    assert!(!s.bit("%Q0.0"));
}

#[test]
fn temporizador_ton_activa_la_salida_a_los_2_segundos() {
    let mut e = ent("NormalContact", 0, 0, "Left, Right", Some("%I0.0"));
    e += &ent("Timer", 0, 1, "Left, Right", Some("%TM0"));
    e += &lines(0, 3, 9);
    e += &ent("Coil", 0, 10, "Left", Some("%Q0.0"));
    let cfg = "<Timers><TimerTM><Address>%TM0</Address><Preset>2</Preset><Base>OneSecond</Base></TimerTM></Timers>";
    let mut s = Simulator::new(proyecto(&e, cfg));
    s.write("%I0.0", 1).unwrap();
    s.run_ms(1900);
    assert!(!s.bit("%Q0.0"));
    s.run_ms(200);
    assert!(s.bit("%Q0.0"));
    assert_eq!(s.timer_state("%TM0").unwrap().value, 2);
    s.write("%I0.0", 0).unwrap();
    s.scan();
    assert!(!s.bit("%Q0.0"));
}

#[test]
fn contador_cuenta_flancos_y_activa_d_en_el_preset() {
    // CU (fila 2) <- %I0.0; D (fila 1) -> %Q0.0
    let mut e = ent("NormalContact", 2, 0, "Left, Right", Some("%I0.0"));
    e += &ent("Line", 2, 1, "Left, Right", None);
    e += &ent("Counter", 0, 2, "Left, Right", Some("%C0"));
    e += &lines(1, 4, 9);
    e += &ent("Coil", 1, 10, "Left", Some("%Q0.0"));
    let cfg = "<Counters><Counter><Address>%C0</Address><Preset>2</Preset></Counter></Counters>";
    let mut s = Simulator::new(proyecto(&e, cfg));
    for _ in 0..2 {
        s.write("%I0.0", 1).unwrap();
        s.scan();
        s.write("%I0.0", 0).unwrap();
        s.scan();
    }
    assert_eq!(s.read("%C0.V").unwrap(), 2);
    assert!(s.bit("%Q0.0"));
}

#[test]
fn comparacion_y_operacion() {
    // %MW0 >= 5 -> %MW1 := %MW0 * 2
    let mut e = ent("Comparison", 0, 0, "Left, Right", None).replace(
        "<Row>",
        "<ComparisonExpression>%MW0 &gt;= 5</ComparisonExpression><Row>",
    );
    e += &lines(0, 2, 8);
    e += &ent("Operation", 0, 9, "Left", None).replace(
        "<Row>",
        "<OperationExpression>%MW1 := %MW0 * 2</OperationExpression><Row>",
    );
    let mut s = Simulator::new(proyecto(&e, ""));
    s.write("%MW0", 4).unwrap();
    s.scan();
    assert_eq!(s.read("%MW1").unwrap(), 0);
    s.write("%MW0", 6).unwrap();
    s.scan();
    assert_eq!(s.read("%MW1").unwrap(), 12);
    assert!(s.errors.is_empty(), "{:?}", s.errors);
}

#[test]
fn operaciones_reales_se_ejecutan_y_se_prueban_con_guion() {
    let e = ent("Operation", 0, 0, "Left", None).replace(
        "<Row>",
        "<OperationExpression>%MF0 := %MF0 * 2.0</OperationExpression><Row>",
    );
    let mut s = Simulator::new(proyecto(&e, ""));
    let mut output = Vec::new();
    let report = run_script(
        &mut s,
        "set %MF0 1.25\nscan\nexpect %MF0 = 2.5\nprint %MF0\ndump",
        &mut output,
    )
    .unwrap();
    assert_eq!(report.passed, 1);
    assert_eq!(report.failed, 0);
    assert!(String::from_utf8(output).unwrap().contains("%MF0 = 2.5"));
    assert!(s.errors.is_empty(), "{:?}", s.errors);
}

#[test]
fn flanco_ascendente_conduce_un_solo_scan() {
    let mut e = ent("RisingEdge", 0, 0, "Left, Right", Some("%I0.0"));
    e += &lines(0, 1, 9);
    e += &ent("SetCoil", 0, 10, "Left", Some("%M0"));
    let mut s = Simulator::new(proyecto(&e, ""));
    s.write("%I0.0", 1).unwrap();
    s.scan();
    assert!(s.bit("%M0"));
    s.write("%M0", 0).unwrap();
    s.scan();
    assert!(!s.bit("%M0"), "no vuelve a disparar mientras sigue en 1");
}

#[test]
fn guion_set_run_expect() {
    let mut s = Simulator::new(enclavamiento());
    let mut out = Vec::new();
    let r = run_script(
        &mut s,
        "set %I0.0 1\nscan\nset %I0.0 0\nscan 2\nexpect %Q0.0 = 1\nset %I0.1 1\nscan\nexpect %Q0.0 = 1  # debe fallar\nprint %Q0.0\n",
        &mut out,
    )
    .unwrap();
    assert_eq!((r.passed, r.failed), (1, 1));
    let txt = String::from_utf8(out).unwrap();
    assert!(txt.contains("FALLA") && txt.contains("%Q0.0 = 0"), "{txt}");
    assert!(run_script(&mut s, "volar", &mut Vec::new()).is_err());
}

#[test]
fn tiempos_del_guion() {
    assert_eq!(parse_time("250ms"), Ok(250));
    assert_eq!(parse_time("2s"), Ok(2000));
    assert_eq!(parse_time("1.5s"), Ok(1500));
    assert_eq!(parse_time("1min"), Ok(60_000));
    assert!(parse_time("5").is_err());
}

#[test]
fn reloj_s4_alterna_con_scan_por_defecto() {
    let mut s = Simulator::new(proyecto("", ""));
    let first = s.read("%S4").unwrap();
    s.scan();
    let second = s.read("%S4").unwrap();
    assert_ne!(first, second, "%S4 no debe quedar trabado cuando scan_ms = 10");
}

#[test]
fn wordbit_de_salida_analogica_se_aplica_al_final_del_scan() {
    let mut e = ent("Operation", 0, 0, "Left", None).replace(
        "<Row>",
        "<OperationExpression>%QW0.100:X0 := 1</OperationExpression><Row>",
    );
    e += &ent("Operation", 1, 0, "Left", None).replace(
        "<Row>",
        "<OperationExpression>%MW0 := %QW0.100:X0</OperationExpression><Row>",
    );
    let mut s = Simulator::new(proyecto(&e, ""));
    s.scan();
    assert_eq!(s.read("%MW0").unwrap(), 0, "dentro del mismo scan aún se lee el valor previo");
    assert_eq!(s.read("%QW0.100:X0").unwrap(), 1, "al final del scan se aplica %QW0.100:X0");
}
