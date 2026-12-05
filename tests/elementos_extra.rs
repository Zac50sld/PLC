//! Tests de elementos que todavía no aparecieron en archivos reales
//! (`FallingEdge`, `NegatedCoil`) y del `ResetCoil`, con fixtures mínimos.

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

fn proyecto(elementos: &str) -> Project {
    let xml = format!(
        "<ProjectDescriptor><Name>t</Name><SoftwareConfiguration><Pous><ProgramOrganizationUnits>\
         <Name>P</Name><Rungs><RungEntity><LadderElements>{elementos}</LadderElements>\
         </RungEntity></Rungs></ProgramOrganizationUnits></Pous></SoftwareConfiguration></ProjectDescriptor>"
    );
    let p = parse_str(&xml).unwrap();
    assert!(p.all_issues().is_empty(), "{:?}", p.all_issues());
    p
}

#[test]
fn flanco_descendente_conduce_un_solo_scan() {
    let mut e = ent("FallingEdge", 0, 0, "Left, Right", Some("%I0.0"));
    e += &lines(0, 1, 9);
    e += &ent("SetCoil", 0, 10, "Left", Some("%M0"));
    let mut s = Simulator::new(proyecto(&e));
    s.write("%I0.0", 1).unwrap();
    s.scan();
    assert!(!s.bit("%M0"), "subir no dispara un flanco descendente");
    s.write("%I0.0", 0).unwrap();
    s.scan();
    assert!(s.bit("%M0"), "al bajar dispara");
    s.write("%M0", 0).unwrap();
    s.scan();
    assert!(!s.bit("%M0"), "no vuelve a disparar mientras sigue en 0");
}

#[test]
fn bobina_negada_invierte_la_energia() {
    let mut e = ent("NormalContact", 0, 0, "Left, Right", Some("%I0.0"));
    e += &lines(0, 1, 9);
    e += &ent("NegatedCoil", 0, 10, "Left", Some("%Q0.0"));
    let mut s = Simulator::new(proyecto(&e));
    s.scan();
    assert!(s.bit("%Q0.0"), "sin energía la bobina negada vale 1");
    s.write("%I0.0", 1).unwrap();
    s.scan();
    assert!(!s.bit("%Q0.0"), "con energía vale 0");
}

#[test]
fn bobina_reset_solo_actua_con_energia() {
    let mut e = ent("NormalContact", 0, 0, "Left, Right", Some("%I0.1"));
    e += &lines(0, 1, 9);
    e += &ent("ResetCoil", 0, 10, "Left", Some("%M0"));
    let mut s = Simulator::new(proyecto(&e));
    s.write("%M0", 1).unwrap();
    s.scan();
    assert!(s.bit("%M0"), "sin energía no toca el bit");
    s.write("%I0.1", 1).unwrap();
    s.scan();
    assert!(!s.bit("%M0"), "con energía lo baja");
    assert!(s.errors.is_empty(), "{:?}", s.errors);
}
