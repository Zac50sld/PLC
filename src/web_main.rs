use std::net::TcpListener;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

const AYUDA: &str = "\
smbp-web — simulador de ladder .smbp en el navegador

USO:
    smbp-web <archivo.smbp> [--puerto N] [--no-abrir]

Levanta un servidor local (sólo accesible desde esta computadora) y abre el navegador con
el ladder en vivo, una tabla para activar cada entrada y los enlaces salida -> entrada.
Con Ctrl+C se cierra.
";

fn abrir(url: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

fn main() -> ExitCode {
    let mut file: Option<String> = None;
    let mut port: u16 = 8080;
    let mut open = true;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{AYUDA}");
                return ExitCode::SUCCESS;
            }
            "--no-abrir" => open = false,
            "--puerto" => match args.next().and_then(|s| s.parse().ok()) {
                Some(p) => port = p,
                None => {
                    eprintln!("--puerto necesita un número (0 elige uno libre)");
                    return ExitCode::FAILURE;
                }
            },
            _ => file = Some(a),
        }
    }
    let Some(file) = file else {
        eprint!("{AYUDA}");
        return ExitCode::FAILURE;
    };
    let bytes = match std::fs::read(&file) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error al leer {file}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let project = match smbp::parse_bytes(&bytes) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let xml = smbp::web::xml_text(&bytes);
    let name = std::path::Path::new(&file)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut live = smbp::web::Live::new(project, &name, xml.as_deref());
    if let Some(x) = &xml {
        live.enable_edit(x.clone(), std::path::PathBuf::from(&file), bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
    }
    println!(
        "{} entradas, {} salidas digitales",
        live.inputs().len(),
        live.outputs().len()
    );
    for l in live.analog_summary() {
        println!("analógica {l}");
    }

    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("no se pudo usar el puerto {port}: {e}. Probá con --puerto 8081 o --puerto 0");
            return ExitCode::FAILURE;
        }
    };
    let actual_port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(e) => {
            eprintln!("no se pudo leer el puerto local: {e}");
            return ExitCode::FAILURE;
        }
    };
    let url = format!("http://127.0.0.1:{actual_port}/");
    println!("Simulador en {url}  (Ctrl+C para cerrar)");
    if open {
        abrir(&url);
    }
    smbp::web::serve(Arc::new(Mutex::new(live)), listener);
    ExitCode::SUCCESS
}
