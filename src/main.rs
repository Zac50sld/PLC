use std::path::PathBuf;
use std::process::ExitCode;

const AYUDA: &str = "\
smbp-view — lector y visualizador de ladder .smbp

USO:
    smbp-view <archivo.smbp> [opciones]

OPCIONES:
    -o, --salida <archivo.html>   Dónde escribir el HTML (por defecto, junto al .smbp)
        --guion <archivo.txt>    Ejecuta un guion y colorea la energía del último scan
        --info                    Sólo imprime el resumen del proyecto, sin generar HTML
        --check                   Lista las conexiones sin cerrar; sale con código 2 si hay
    -h, --help                    Muestra esta ayuda
";

fn main() -> ExitCode {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut script: Option<PathBuf> = None;
    let mut info = false;
    let mut check = false;

    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{AYUDA}");
                return ExitCode::SUCCESS;
            }
            "--info" => info = true,
            "--check" => check = true,
            "-o" | "--salida" => match args.next() {
                Some(p) => output = Some(PathBuf::from(p)),
                None => {
                    eprintln!("falta el valor de {a}");
                    return ExitCode::FAILURE;
                }
            },
            "--guion" => match args.next() {
                Some(p) => script = Some(PathBuf::from(p)),
                None => {
                    eprintln!("falta el valor de {a}");
                    return ExitCode::FAILURE;
                }
            },
            other if other.starts_with('-') => {
                eprintln!("opción desconocida: {other}\n\n{AYUDA}");
                return ExitCode::FAILURE;
            }
            other => input = Some(PathBuf::from(other)),
        }
    }

    let Some(input) = input else {
        eprint!("{AYUDA}");
        return ExitCode::FAILURE;
    };

    let project = match smbp::parse_file(&input) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    if info {
        print!("{}", project.summary());
        return ExitCode::SUCCESS;
    }

    if check {
        let issues = project.all_issues();
        if issues.is_empty() {
            println!("Sin problemas: todas las conexiones cierran.");
            return ExitCode::SUCCESS;
        }
        for (pou, rung, i) in &issues {
            println!("[{pou} · rung {rung}] {}", i.message);
        }
        println!("{} problema(s).", issues.len());
        return ExitCode::from(2);
    }

    let out = output.unwrap_or_else(|| input.with_extension("html"));
    let source = input
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let html = if let Some(path) = script {
        let text = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error al leer {}: {e}", path.display());
                return ExitCode::FAILURE;
            }
        };
        let mut sim = smbp::Simulator::new(project.clone());
        let mut output = Vec::new();
        let report = match smbp::script::run_script(&mut sim, &text, &mut output) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("error en el guion: {e}");
                return ExitCode::FAILURE;
            }
        };
        print!("{}", String::from_utf8_lossy(&output));
        if report.failed > 0 {
            eprintln!("{} expectativa(s) fallaron; se generará la instantánea igualmente.", report.failed);
        }
        smbp::html::render_project_html_with_sim(&project, &source, &sim)
    } else {
        smbp::html::render_project_html(&project, &source)
    };
    if let Err(e) = std::fs::write(&out, html) {
        eprintln!("error al escribir {}: {e}", out.display());
        return ExitCode::FAILURE;
    }
    println!(
        "{} POU, {} rungs -> {}",
        project.pous.len(),
        project.rung_count(),
        out.display()
    );
    println!("Nota: el HTML es estático (no simula ni edita). Para simular o editar: smbp-web \"ruta\\proyecto.smbp\"");
    ExitCode::SUCCESS
}
