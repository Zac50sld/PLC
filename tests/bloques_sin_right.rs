use smbp::expr::Env;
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

/// Rung estilo MULTIFB: el temporizador viene con `Left` solamente, pero su `Q` está cableada.
fn rung() -> Project {
    let mut e = ent("NormalContact", 0, 0, "Left, Right", Some("%I0.0"));
    e += &ent("Timer", 0, 1, "Left", Some("%TM0"));
    for c in 3..=9 {
        e += &ent("Line", 0, c, "Left, Right", None);
    }
    e += &ent("Coil", 0, 10, "Left", Some("%Q0.0"));
    let xml = format!(
        "<ProjectDescriptor><Name>t</Name><SoftwareConfiguration><Pous><ProgramOrganizationUnits>\
         <Name>P</Name><Rungs><RungEntity><LadderElements>{e}</LadderElements></RungEntity></Rungs>\
         </ProgramOrganizationUnits></Pous><Timers><TimerTM><Address>%TM0</Address><Preset>1</Preset>\
         <Base>OneSecond</Base></TimerTM></Timers></SoftwareConfiguration></ProjectDescriptor>"
    );
    parse_str(&xml).unwrap()
}

#[test]
fn bloque_sin_right_no_da_aviso() {
    assert!(rung().all_issues().is_empty(), "{:?}", rung().all_issues());
}

#[test]
fn bloque_sin_right_igual_alimenta_la_salida() {
    let mut s = Simulator::new(rung());
    s.write("%I0.0", 1).unwrap();
    s.run_ms(900);
    assert!(!s.bit("%Q0.0"));
    s.run_ms(200);
    assert!(s.bit("%Q0.0"));
    assert_eq!(s.read("%TM0.Q").unwrap(), 1);
}

#[test]
fn el_aviso_dice_fila_y_columna() {
    let e = ent("NormalContact", 2, 3, "Left, Right", Some("%I0.0"));
    let xml = format!(
        "<ProjectDescriptor><Name>t</Name><SoftwareConfiguration><Pous><ProgramOrganizationUnits>\
         <Name>P</Name><Rungs><RungEntity><LadderElements>{e}</LadderElements></RungEntity></Rungs>\
         </ProgramOrganizationUnits></Pous></SoftwareConfiguration></ProjectDescriptor>"
    );
    let p = parse_str(&xml).unwrap();
    let msgs: Vec<String> = p.all_issues().into_iter().map(|(_, _, i)| i.message).collect();
    assert!(msgs.iter().any(|m| m.contains("fila 2, columna 3")), "{msgs:?}");
}
