use smbp::html::render_project_html;
use smbp::render::render_rung_svg;
use smbp::*;

/// Una entrada de `LadderEntity`.
fn ent(kind: &str, row: usize, col: usize, conn: &str, desc: Option<&str>) -> String {
    let d = desc
        .map(|d| format!("<Descriptor>{d}</Descriptor>"))
        .unwrap_or_default();
    format!(
        "<LadderEntity><ElementType>{kind}</ElementType>{d}<Row>{row}</Row><Column>{col}</Column>\
         <ChosenConnection>{conn}</ChosenConnection></LadderEntity>"
    )
}

fn proyecto(elementos: &str, extra_cfg: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<ProjectDescriptor>
  <ProjectVersion>3.0.0.0</ProjectVersion>
  <Name>prueba &amp; co</Name>
  <SoftwareConfiguration>
    <Pous>
      <ProgramOrganizationUnits>
        <Name>Principal</Name>
        <SectionNumber>0</SectionNumber>
        <Rungs>
          <RungEntity>
            <LadderElements>{elementos}</LadderElements>
            <InstructionLines><InstructionLineEntity><InstructionLine>LD    %I0.0</InstructionLine></InstructionLineEntity></InstructionLines>
            <Name>Rung &lt;uno&gt;</Name>
            <MainComment>Comentario</MainComment>
          </RungEntity>
        </Rungs>
      </ProgramOrganizationUnits>
    </Pous>
    {extra_cfg}
  </SoftwareConfiguration>
</ProjectDescriptor>"#
    )
}

/// Tres contactos en paralelo que alimentan una bobina y un set (ejemplo 1 del usuario).
fn rung_paralelo() -> String {
    let mut e = String::new();
    e += &ent("NormalContact", 0, 0, "Down, Left, Right", Some("%I0.0"));
    e += &ent("NormalContact", 1, 0, "Up, Down, Left", Some("%I0.1"));
    e += &ent("NormalContact", 2, 0, "Up, Left", Some("%I0.2"));
    for c in 1..9 {
        e += &ent("Line", 0, c, "Left, Right", None);
    }
    e += &ent("Line", 0, 9, "Down, Left, Right", None);
    e += &ent("Coil", 0, 10, "Left", Some("%Q0.0"));
    e += &ent("VerticalLine", 1, 9, "Up, Right", None);
    e += &ent("SetCoil", 1, 10, "Left", Some("%Q0.2"));
    e
}

#[test]
fn conexiones_se_parsean() {
    let c = Connections::parse("Down, Left, Right");
    assert!(c.down && c.left && c.right && !c.up);
    assert_eq!(Connections::parse(""), Connections::default());
}

#[test]
fn tamanos_de_los_elementos() {
    assert_eq!(ElementKind::Timer.width(), 2);
    assert_eq!(ElementKind::Counter.height(), 4);
    assert_eq!(ElementKind::Drum.height(), 2);
    assert_eq!(ElementKind::Operation.width(), 2);
    assert_eq!(ElementKind::NormalContact.width(), 1);
    assert_eq!(ElementKind::from_xml("Algo"), ElementKind::Other("Algo".into()));
}

#[test]
fn lee_pou_rung_y_elementos() {
    let p = parse_str(&proyecto(&rung_paralelo(), "")).unwrap();
    assert_eq!(p.name, "prueba & co");
    assert_eq!(p.pous.len(), 1);
    let r = &p.pous[0].rungs[0];
    assert_eq!(r.name, "Rung <uno>");
    assert_eq!(r.comment.as_deref(), Some("Comentario"));
    assert_eq!(r.elements.len(), 15);
    assert_eq!(r.il[0].text, "LD    %I0.0");
    assert_eq!((r.rows(), r.cols()), (3, 11));
    assert_eq!(p.element_counts()["Line"], 9);
}

#[test]
fn rung_paralelo_cierra_y_dibuja_tres_uniones() {
    let p = parse_str(&proyecto(&rung_paralelo(), "")).unwrap();
    let r = &p.pous[0].rungs[0];
    assert!(r.issues().is_empty(), "{:?}", r.issues());
    let svg = render_rung_svg(&p, r);
    assert_eq!(svg.matches(r#"class="dot""#).count(), 3);
    assert!(svg.contains("%I0.0") && svg.contains("<circle"));
}

#[test]
fn detecta_conexion_sin_cerrar() {
    let e = ent("NormalContact", 0, 0, "Left, Right", Some("%I0.0"));
    let p = parse_str(&proyecto(&e, "")).unwrap();
    let issues = p.pous[0].rungs[0].issues();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].kind, IssueKind::DanglingRight);
}

#[test]
fn detecta_superposicion() {
    let mut e = ent("Timer", 0, 1, "Left, Right", Some("%TM0"));
    e += &ent("NormalContact", 1, 2, "Left", Some("%M0"));
    let p = parse_str(&proyecto(&e, "")).unwrap();
    assert!(p.pous[0].rungs[0]
        .issues()
        .iter()
        .any(|i| i.kind == IssueKind::Overlap));
}

#[test]
fn bloque_con_pin_conectado_en_otra_fila_no_da_aviso() {
    // Tambor con la entrada U (fila 1) cableada y `Left` en el ancla.
    let mut e = ent("Drum", 0, 3, "Left", Some("%DR0"));
    e += &ent("NormalContact", 1, 0, "Left, Right", Some("%M3"));
    e += &ent("Line", 1, 1, "Left, Right", None);
    e += &ent("Line", 1, 2, "Left, Right", None);
    let p = parse_str(&proyecto(&e, "")).unwrap();
    assert!(p.pous[0].rungs[0].issues().is_empty());
}

#[test]
fn configuracion_de_bloques() {
    let cfg = r#"
      <Timers>
        <TimerTM><Address>%TM0</Address><Index>0</Index><Symbol>T_UNO</Symbol><Preset>3</Preset><Base>OneSecond</Base></TimerTM>
        <TimerTM><Address>%TM1</Address><Index>1</Index><Type>TOF</Type><Base>OneHundredMilliSeconds</Base></TimerTM>
      </Timers>
      <Counters><Counter><Address>%C0</Address><Index>0</Index><Preset>5</Preset></Counter></Counters>
      <Drums><Drum><Address>%DR0</Address><Index>0</Index><StepsNumber>2</StepsNumber><Bits>
        <BitForDrum><Index>0</Index><Steps><Step><Used>true</Used></Step><Step /></Steps><Outputs>%M11</Outputs></BitForDrum>
        <BitForDrum><Index>1</Index><Steps><Step /><Step><Available>false</Available></Step></Steps></BitForDrum>
      </Bits></Drum></Drums>"#;
    let p = parse_str(&proyecto("", cfg)).unwrap();
    assert_eq!(p.timer("%TM0").unwrap().kind, "TON");
    assert_eq!(p.timer("%TM0").unwrap().preset, Some(3));
    assert_eq!(p.timer("%TM1").unwrap().kind, "TOF");
    assert_eq!(base_label(p.timer("%TM1").unwrap().base.as_deref().unwrap()), "100 ms");
    assert_eq!(p.counter("%C0").unwrap().preset, Some(5));
    let d = p.drum("%DR0").unwrap();
    assert_eq!(d.steps_number, Some(2));
    // El bit sin salida ni pasos usados se descarta.
    assert_eq!(d.bits.len(), 1);
    assert_eq!(d.bits[0].steps, vec![StepState::On, StepState::Off]);
}

#[test]
fn bloques_muestran_su_configuracion_en_el_svg() {
    let mut e = ent("Timer", 0, 1, "Left, Right", Some("%TM0"));
    e += &ent("NormalContact", 0, 0, "Left, Right", Some("%M0"));
    let cfg = "<Timers><TimerTM><Address>%TM0</Address><Preset>3</Preset><Base>OneSecond</Base></TimerTM></Timers>";
    let p = parse_str(&proyecto(&e, cfg)).unwrap();
    let svg = render_rung_svg(&p, &p.pous[0].rungs[0]);
    assert!(svg.contains("TON") && svg.contains("Pr: 3") && svg.contains("Base: 1 s"));
}

#[test]
fn tipo_desconocido_se_conserva_y_se_dibuja() {
    let e = ent("MagiaNueva", 0, 0, "Left", None);
    let p = parse_str(&proyecto(&e, "")).unwrap();
    assert_eq!(
        p.pous[0].rungs[0].elements[0].kind,
        ElementKind::Other("MagiaNueva".into())
    );
    assert!(render_rung_svg(&p, &p.pous[0].rungs[0]).contains("MagiaNueva"));
}

#[test]
fn html_escapa_el_contenido() {
    let p = parse_str(&proyecto(&rung_paralelo(), "")).unwrap();
    let html = render_project_html(&p, "archivo.smbp");
    assert!(html.contains("prueba &amp; co"));
    assert!(html.contains("Rung &lt;uno&gt;"));
    assert!(!html.contains("Rung <uno>"));
}

#[test]
fn html_avisa_que_es_estatico() {
    let p = parse_str(&proyecto(&rung_paralelo(), "")).unwrap();
    let html = render_project_html(&p, "archivo.smbp");
    assert!(html.contains("no simula ni edita"));
    assert!(html.contains("smbp-web"));
}

#[test]
fn acepta_bom_utf8_y_utf16() {
    let xml = proyecto(&rung_paralelo(), "");
    let mut con_bom = vec![0xEF, 0xBB, 0xBF];
    con_bom.extend_from_slice(xml.as_bytes());
    assert_eq!(parse_bytes(&con_bom).unwrap().pous.len(), 1);

    let mut utf16 = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() {
        utf16.extend_from_slice(&u.to_le_bytes());
    }
    assert_eq!(parse_bytes(&utf16).unwrap().pous.len(), 1);
}

#[test]
fn errores_claros() {
    assert!(matches!(parse_str("<a>"), Err(ParseError::Xml(_))));
    assert!(matches!(parse_str("<Otra/>"), Err(ParseError::Structure(_))));
    assert!(matches!(parse_bytes(b"PK\x03\x04..."), Err(ParseError::Encoding(_))));
    let sin_fila = "<LadderEntity><ElementType>Line</ElementType><Column>0</Column></LadderEntity>";
    let err = parse_str(&proyecto(sin_fila, "")).unwrap_err();
    assert!(err.to_string().contains("Row"), "{err}");
}
