use std::io::Read;
use std::process::ExitCode;

const AYUDA: &str = "\
smbp-sim — simulador de ladder .smbp

USO:
    smbp-sim <archivo.smbp> <guion.txt | ->  [--scan-ms N] [--errores]

El guion es un archivo de texto con comandos (set, run, scan, print, expect, dump);
con `-` se lee desde la entrada estándar. Sale con código 2 si algún `expect` falla.
";

fn main() -> ExitCode {
    let mut files: Vec<String> = Vec::new();
    let mut scan_ms: Option<u64> = None;
    let mut show_errors = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{AYUDA}");
                return ExitCode::SUCCESS;
            }
            "--errores" => show_errors = true,
            "--scan-ms" => match args.next().and_then(|s| s.parse().ok()) {
                Some(n) if n > 0 => scan_ms = Some(n),
                _ => {
                    eprintln!("--scan-ms necesita un número mayor que 0");
                    return ExitCode::FAILURE;
                }
            },
            _ => files.push(a),
        }
    }
    if files.len() != 2 {
        eprint!("{AYUDA}");
        return ExitCode::FAILURE;
    }

    let project = match smbp::parse_file(&files[0]) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let script = if files[1] == "-" {
        let mut s = String::new();
        if let Err(e) = std::io::stdin().read_to_string(&mut s) {
            eprintln!("error al leer la entrada: {e}");
            return ExitCode::FAILURE;
        }
        s
    } else {
        match std::fs::read_to_string(&files[1]) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error al leer {}: {e}", files[1]);
                return ExitCode::FAILURE;
            }
        }
    };

    let mut sim = smbp::Simulator::new(project);
    if let Some(n) = scan_ms {
        sim.scan_ms = n;
    }
    let mut out = std::io::stdout();
    let rep = match smbp::script::run_script(&mut sim, &script, &mut out) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    if show_errors {
        for e in &sim.errors {
            eprintln!("aviso: {e}");
        }
    }
    println!(
        "t = {} ms · {} scans · expect: {} ok, {} fallaron",
        sim.time_ms, sim.scans, rep.passed, rep.failed
    );
    if rep.failed > 0 {
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    }
}
