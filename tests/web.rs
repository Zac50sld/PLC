use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use smbp::web::{js, read_io, serve, url_decode, Live};
use smbp::*;

fn ent(kind: &str, col: usize, conn: &str, desc: Option<&str>) -> String {
    let d = desc
        .map(|d| format!("<Descriptor>{d}</Descriptor>"))
        .unwrap_or_default();
    format!(
        "<LadderEntity><ElementType>{kind}</ElementType>{d}<Row>0</Row><Column>{col}</Column>\
         <ChosenConnection>{conn}</ChosenConnection></LadderEntity>"
    )
}

/// Rung: contacto -> líneas -> bobina.
fn rung(contact: &str, coil: &str) -> String {
    let mut e = ent("NormalContact", 0, "Left, Right", Some(contact));
    for c in 1..=9 {
        e += &ent("Line", c, "Left, Right", None);
    }
    e += &ent("Coil", 10, "Left", Some(coil));
    format!("<RungEntity><LadderElements>{e}</LadderElements></RungEntity>")
}

/// %I0.0 -> %Q0.0  y  %I0.1 -> %M0, con E/S configuradas.
fn xml() -> String {
    format!(
        "<ProjectDescriptor><Name>t</Name><SoftwareConfiguration><Pous><ProgramOrganizationUnits>\
         <Name>P</Name><Rungs>{}{}</Rungs></ProgramOrganizationUnits></Pous></SoftwareConfiguration>\
         <HardwareConfiguration><Plc><Cpu>\
         <DigitalInputs><DiscretInput><Address>%I0.0</Address><Symbol>START</Symbol></DiscretInput>\
         <DiscretInput><Address>%I0.1</Address></DiscretInput></DigitalInputs>\
         <DigitalOutputs><DiscretOutput><Address>%Q0.0</Address><Symbol>MOTOR &amp; co</Symbol></DiscretOutput></DigitalOutputs>\
         </Cpu></Plc></HardwareConfiguration></ProjectDescriptor>",
        rung("%I0.0", "%Q0.0"),
        rung("%I0.1", "%M0")
    )
}

fn live() -> Live {
    let x = xml();
    Live::new(parse_str(&x).unwrap(), "t.smbp", Some(&x))
}

#[test]
fn lee_entradas_y_salidas_configuradas() {
    let (i, o) = read_io(&xml());
    assert_eq!(i.len(), 2);
    assert_eq!(i[0].address, "%I0.0");
    assert_eq!(i[0].symbol.as_deref(), Some("START"));
    assert_eq!(i[1].symbol, None);
    assert_eq!(o[0].symbol.as_deref(), Some("MOTOR & co"));
}

#[test]
fn sin_configuracion_usa_las_e_s_de_los_rungs() {
    let x = xml();
    let sin_hw = x.split("<HardwareConfiguration>").next().unwrap().to_string() + "</ProjectDescriptor>";
    let l = Live::new(parse_str(&sin_hw).unwrap(), "t", Some(&sin_hw));
    let addrs: Vec<&str> = l.inputs().iter().map(|p| p.address.as_str()).collect();
    assert_eq!(addrs, ["%I0.0", "%I0.1"]);
}

#[test]
fn decodifica_y_escapa() {
    assert_eq!(url_decode("%25I0.0"), "%I0.0");
    assert_eq!(url_decode("a+b%20c"), "a b c");
    assert_eq!(url_decode("100%"), "100%");
    assert_eq!(url_decode("%zz%é"), "%zz%é");
    assert_eq!(js("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
}

#[test]
fn entrada_manual_mantenida_y_soltada() {
    let mut l = live();
    assert_eq!(l.handle("/api/set", "a=%25I0.0&v=1").status, 200);
    l.advance(100.0);
    assert!(l.sim().bit("%Q0.0"));
    assert!(l.state_json().contains("\"in\":[[1,0,1]"));
    l.handle("/api/set", "a=%25I0.0&v=0");
    l.advance(50.0);
    assert!(!l.sim().bit("%Q0.0"));
}

#[test]
fn enlace_salida_entrada() {
    let mut l = live();
    l.handle("/api/set", "a=%25I0.0&v=1");
    l.advance(100.0);
    assert!(!l.sim().bit("%M0"), "sin enlace %I0.1 no se activa");
    assert_eq!(l.handle("/api/link", "out=%25Q0.0&in=%25I0.1").status, 200);
    l.advance(100.0);
    assert!(l.sim().bit("%M0"), "%Q0.0 activa %I0.1");
    assert!(l.state_json().contains("\"links\":[[\"%Q0.0\",\"%I0.1\"]]"));
    l.handle("/api/unlink", "out=%25Q0.0&in=%25I0.1");
    l.advance(100.0);
    assert!(!l.sim().bit("%M0"));
}

#[test]
fn rechaza_datos_invalidos() {
    let mut l = live();
    assert_eq!(l.handle("/api/set", "a=%25I9.9&v=1").status, 400);
    assert_eq!(l.handle("/api/link", "out=%25I0.0&in=%25I0.1").status, 400);
    assert_eq!(l.handle("/api/ctl", "cmd=speed&v=0").status, 400);
    assert_eq!(l.handle("/api/ctl", "cmd=volar").status, 400);
    assert_eq!(l.handle("/nada", "").status, 404);
}

#[test]
fn pausa_velocidad_y_reinicio() {
    let mut l = live();
    l.advance(100.0);
    assert_eq!(l.sim().scans, 10);
    l.handle("/api/ctl", "cmd=speed&v=10");
    l.advance(100.0);
    assert_eq!(l.sim().scans, 110);
    l.handle("/api/ctl", "cmd=pause");
    l.advance(100.0);
    assert_eq!(l.sim().scans, 110);
    l.handle("/api/ctl", "cmd=play");
    l.handle("/api/ctl", "cmd=reset");
    assert_eq!(l.sim().scans, 0);
}

#[test]
fn la_pagina_trae_el_panel_y_el_ladder() {
    let mut l = live();
    let r = l.handle("/", "");
    assert_eq!(r.status, 200);
    assert!(r.body.contains("id=\"live\"") && r.body.contains("rung-svg") && r.body.contains("/api/state"));
}

#[test]
fn servidor_real_por_socket() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let l = Arc::new(Mutex::new(live()));
    std::thread::spawn(move || serve(l, listener));

    let get = |host: &str| {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "GET /api/state HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    };
    let ok = get(&format!("127.0.0.1:{port}"));
    assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
    assert!(ok.contains("{\"t\":"));
    assert!(get("evil.com").starts_with("HTTP/1.1 403"));
    assert!(get("localhost.evil.com").starts_with("HTTP/1.1 403"));
    assert!(get("127.0.0.1.evil.com").starts_with("HTTP/1.1 403"));

    // POST con Origin externo se bloquea (CSRF).
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        s,
        "POST /api/ctl?cmd=pause HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://evil.com\r\n\r\n"
    )
    .unwrap();
    let mut csrf = String::new();
    s.read_to_string(&mut csrf).unwrap();
    assert!(csrf.starts_with("HTTP/1.1 403"), "{csrf}");
}

#[test]
fn entradas_analogicas_se_detectan_y_se_escriben() {
    use smbp::web::scan_words;
    let mut v = Vec::new();
    scan_words("%IW0.100 > 500 AND %iw0.101 < 3 %IW0.100 %IW7", "%IW", &mut v);
    assert_eq!(v, ["%IW0.100", "%IW0.101"]);

    // La dirección aparece en el XML (configuración del módulo analógico).
    let x = xml().replace("<Name>t</Name>", "<Name>t</Name><Note>%IW0.100 y %QW0.100</Note>");
    let mut l = Live::new(parse_str(&x).unwrap(), "t.smbp", Some(&x));
    assert!(l.handle("/api/info", "").body.contains("\"ain\":[{\"a\":\"%IW0.100\""));
    assert_eq!(l.handle("/api/analog", "a=%25IW0.100&v=7500").status, 200);
    assert_eq!(l.handle("/api/analog", "a=%25IW0.100&v=20000").status, 400);
    assert_eq!(l.handle("/api/analog", "a=%25IW9.9&v=1").status, 400);
    l.advance(100.0);
    assert!(l.state_json().contains("\"ain\":[7500]"), "{}", l.state_json());
    assert!(l.state_json().contains("\"aout\":[0]"));
}

#[test]
fn rango_analogico_se_lee_de_la_configuracion() {
    use smbp::web::read_analog_ranges;
    let cfg = "<AnalogInputs>\
        <AnalogIO><Address>%IW0.100</Address><Type>0 - 10 V</Type><Minimum>0</Minimum><Maximum>1000</Maximum></AnalogIO>\
        <AnalogIO><Address>%IW0.101</Address><Scope>Customized</Scope><MinValue>100</MinValue><MaxValue>900</MaxValue></AnalogIO>\
        <AnalogIO><Address>%QW0.100</Address><Minimum>0</Minimum><Maximum>5000</Maximum></AnalogIO>\
        <AnalogIO><Address>%IW0.102</Address><Minimum>50</Minimum><Maximum>10</Maximum></AnalogIO>\
        </AnalogInputs>";
    let x = xml().replace("</HardwareConfiguration>", &format!("{cfg}</HardwareConfiguration>"));
    let r = read_analog_ranges(&x);
    assert_eq!(r.get("%IW0.100"), Some(&(0, 1000)));
    assert_eq!(r.get("%IW0.101"), Some(&(100, 900)));
    assert_eq!(r.get("%QW0.100"), Some(&(0, 5000)));
    assert_eq!(r.get("%IW0.102"), None, "mín > máx se ignora");

    let mut l = Live::new(parse_str(&x).unwrap(), "t.smbp", Some(&x));
    let info = l.handle("/api/info", "").body;
    assert!(info.contains("\"min\":0,\"max\":1000"), "{info}");
    assert_eq!(l.handle("/api/analog", "a=%25IW0.100&v=1000").status, 200);
    assert_eq!(l.handle("/api/analog", "a=%25IW0.100&v=1001").status, 400);
    assert_eq!(l.handle("/api/analog", "a=%25IW0.101&v=50").status, 400);
    // Sin tocar el deslizador, la entrada arranca en su mínimo.
    l.advance(100.0);
    assert!(l.state_json().contains("\"ain\":[1000,100,0]"), "{}", l.state_json());
}

#[test]
fn tipo_de_canal_analogico_se_convierte_a_voltios() {
    use smbp::web::read_analog_voltage_ranges;
    let cfg = "<AnalogInputs>\
        <AnalogIO><Address>%IW0.100</Address><Type_0_10V>0</Type_0_10V><Minimum>0</Minimum><Maximum>1000</Maximum></AnalogIO>\
        <AnalogIO><Address>%QW0.100</Address><Type_0_5V>16</Type_0_5V><Minimum>0</Minimum><Maximum>5000</Maximum></AnalogIO>\
        </AnalogInputs>";
    let x = xml().replace("</HardwareConfiguration>", &format!("{cfg}</HardwareConfiguration>"));
    let ranges = read_analog_voltage_ranges(&x);
    assert_eq!(ranges.get("%IW0.100"), Some(&(0.0, 10.0)));
    assert_eq!(ranges.get("%QW0.100"), Some(&(0.0, 5.0)));
    let info = live_with_xml(&x).handle("/api/info", "").body;
    assert!(info.contains("\"vmin\":0,\"vmax\":10"), "{info}");
    assert!(info.contains("\"vmin\":0,\"vmax\":5"), "{info}");
}

fn live_with_xml(x: &str) -> Live {
    Live::new(parse_str(x).unwrap(), "t.smbp", Some(x))
}

#[test]
fn enlace_analogico_escala_con_retraso_y_acepta_override_manual() {
    let operation = ent("Operation", 0, "Left", None).replace(
        "<Row>",
        "<OperationExpression>%QW0.100 := 5000</OperationExpression><Row>",
    );
    let rung = format!("<RungEntity><LadderElements>{operation}</LadderElements></RungEntity>");
    let mut x = xml().replace("</Rungs>", &format!("{rung}</Rungs>"));
    let cfg = "<AnalogInputs>\
        <AnalogIO><Address>%IW0.100</Address><Type_0_10V>0</Type_0_10V><Minimum>0</Minimum><Maximum>1000</Maximum></AnalogIO>\
        <AnalogIO><Address>%QW0.100</Address><Type_0_5V>16</Type_0_5V><Minimum>0</Minimum><Maximum>5000</Maximum></AnalogIO>\
        </AnalogInputs>";
    x = x.replace("</HardwareConfiguration>", &format!("{cfg}</HardwareConfiguration>"));
    let mut l = live_with_xml(&x);
    assert_eq!(l.handle("/api/analog-link", "out=%25QW0.100&in=%25IW0.100").status, 200);
    l.advance(10.0);
    assert_eq!(l.sim().mem.word("%IW0.100"), 0, "el enlace tiene un scan de retraso");
    l.advance(10.0);
    assert_eq!(l.sim().mem.word("%IW0.100"), 1000, "0..5000 se escala a 0..1000");
    assert!(l.state_json().contains("\"alinks\":[[\"%QW0.100\",\"%IW0.100\"]]"));
    assert_eq!(l.handle("/api/analog", "a=%25IW0.100&v=250").status, 200);
    l.advance(10.0);
    assert_eq!(l.sim().mem.word("%IW0.100"), 250, "el valor manual prevalece");
    assert!(l.state_json().contains("\"ain_manual\":[1]"), "{}", l.state_json());
    // Quitar el override manual devuelve el control al enlace analógico.
    assert_eq!(l.handle("/api/analog-clear", "a=%25IW0.100").status, 200);
    l.advance(10.0);
    assert_eq!(l.sim().mem.word("%IW0.100"), 1000);
    assert!(l.state_json().contains("\"ain_manual\":[0]"));
    // Los enlaces analógicos sobreviven a una recarga por edición.
    let path = std::env::temp_dir().join(format!("smbp_reload_{}.smbp", std::process::id()));
    l.enable_edit(x, path, false);
    assert_eq!(l.handle("/api/edit", "op=addrung&pou=0").status, 200);
    assert!(l.state_json().contains("\"alinks\":[[\"%QW0.100\",\"%IW0.100\"]]"));
    assert!(l.state_json().contains("\"reals\":[") && l.state_json().contains("\"dr\":["));
}
