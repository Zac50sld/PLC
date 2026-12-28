use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const HELP: &str = "\
PLC — lanzador único para abrir, crear y simular proyectos .smbp

Uso:
  Doble clic en smbp-abrir.exe para elegir entre abrir un .smbp o crear uno nuevo.
  Arrastrá un .smbp encima de smbp-abrir.exe para abrirlo directamente.
  Desde consola:
    smbp-abrir.exe \"ruta\\proyecto.smbp\" [--no-build]
    smbp-abrir.exe --nuevo [--no-build]

Compila automáticamente la última versión de smbp-web (cuando hay cambios)
y la ejecuta en un puerto libre. No hace falta crear otro lanzador ni un .bat.
Con Ctrl+C se cierra el simulador.
";

enum Choice {
    Open(PathBuf),
    Create,
    Exit,
}

fn clean_path(s: &str) -> String {
    s.trim().trim_matches('"').trim_matches('\'').to_string()
}

fn read_line(prompt: &str) -> Option<String> {
    print!("{prompt}");
    let _ = io::stdout().flush();
    let mut input = String::new();
    io::stdin().read_line(&mut input).ok()?;
    Some(input.trim().to_string())
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn validate_path(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err(format!("No encuentro el archivo: {}", path.display()));
    }
    let is_smbp = path
        .extension()
        .and_then(|x| x.to_str())
        .map(|x| x.eq_ignore_ascii_case("smbp"))
        .unwrap_or(false);
    if !is_smbp {
        return Err("El archivo debe tener extensión .smbp".into());
    }
    Ok(())
}

fn ask_existing_path() -> Option<PathBuf> {
    loop {
        let raw = read_line("Arrastrá el archivo .smbp acá o pegá su ruta (Enter para salir):\n> ")?;
        let cleaned = clean_path(&raw);
        if cleaned.is_empty() {
            return None;
        }
        let path = PathBuf::from(cleaned);
        match validate_path(&path) {
            Ok(()) => return Some(path),
            Err(err) => eprintln!("{err}"),
        }
    }
}

fn ask_choice() -> Choice {
    println!("PLC — lanzador único para proyectos .smbp\n");
    println!("  [1] Abrir un archivo .smbp existente");
    println!("  [2] Crear un proyecto .smbp nuevo");
    println!("  [Enter] Salir\n");
    println!("También podés pegar o arrastrar un archivo .smbp directamente acá.");

    loop {
        let Some(raw) = read_line("> ") else {
            return Choice::Exit;
        };
        let cleaned = clean_path(&raw);
        if cleaned.is_empty() {
            return Choice::Exit;
        }
        match cleaned.to_ascii_lowercase().as_str() {
            "1" | "abrir" => {
                return match ask_existing_path() {
                    Some(p) => Choice::Open(p),
                    None => Choice::Exit,
                };
            }
            "2" | "n" | "nuevo" | "crear" => return Choice::Create,
            _ => {
                let path = PathBuf::from(&cleaned);
                match validate_path(&path) {
                    Ok(()) => return Choice::Open(path),
                    Err(err) => eprintln!("{err} (o elegí 1 para abrir, 2 para crear uno nuevo)."),
                }
            }
        }
    }
}

fn ask_count(label: &str, default: usize) -> Option<usize> {
    loop {
        let raw = read_line(&format!("{label} [Enter = {default}]: "))?;
        if raw.is_empty() {
            return Some(default);
        }
        match raw.parse::<usize>() {
            Ok(n) if (1..=64).contains(&n) => return Some(n),
            _ => eprintln!("Ingresá un número entre 1 y 64."),
        }
    }
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "proyecto_nuevo".into()
    } else {
        trimmed.into()
    }
}

fn new_project_xml(name: &str, full_path: &Path, inputs: usize, outputs: usize) -> String {
    let mut dis = String::new();
    for i in 0..inputs {
        dis.push_str(&format!(
            "            <DiscretInput>\n\
             \x20             <Address>%I0.{i}</Address>\n\
             \x20             <Index>{i}</Index>\n\
             \x20             <Symbol />\n\
             \x20             <Comment />\n\
             \x20             <DIFiltering>DIFilterings4ms</DIFiltering>\n\
             \x20             <DILatch>DILatchNo</DILatch>\n\
             \x20           </DiscretInput>\n"
        ));
    }
    let mut dos = String::new();
    for i in 0..outputs {
        dos.push_str(&format!(
            "            <DiscretOutput>\n\
             \x20             <Address>%Q0.{i}</Address>\n\
             \x20             <Index>{i}</Index>\n\
             \x20             <Symbol />\n\
             \x20             <Comment />\n\
             \x20           </DiscretOutput>\n"
        ));
    }
    let esc_name = xml_escape(name);
    let esc_full = xml_escape(&full_path.display().to_string());
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <ProjectDescriptor xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\n\
         \x20 <ProjectVersion>3.0.0.0</ProjectVersion>\n\
         \x20 <ManagementLevel>FunctLevelMan21_0</ManagementLevel>\n\
         \x20 <Name>{esc_name}</Name>\n\
         \x20 <FullName>{esc_full}</FullName>\n\
         \x20 <CurrentCultureName>es-ES</CurrentCultureName>\n\
         \x20 <SoftwareConfiguration>\n\
         \x20   <Pous>\n\
         \x20     <ProgramOrganizationUnits>\n\
         \x20       <Name>Principal</Name>\n\
         \x20       <SectionNumber>0</SectionNumber>\n\
         \x20       <Rungs>\n\
         \x20         <RungEntity>\n\
         \x20           <LadderElements />\n\
         \x20           <InstructionLines />\n\
         \x20           <Name />\n\
         \x20           <MainComment />\n\
         \x20           <Label />\n\
         \x20           <IsLadderSelected>true</IsLadderSelected>\n\
         \x20         </RungEntity>\n\
         \x20       </Rungs>\n\
         \x20     </ProgramOrganizationUnits>\n\
         \x20   </Pous>\n\
         \x20   <Timers />\n\
         \x20   <Counters />\n\
         \x20   <Drums />\n\
         \x20 </SoftwareConfiguration>\n\
         \x20 <HardwareConfiguration>\n\
         \x20   <Plc>\n\
         \x20     <Cpu>\n\
         \x20       <Reference>TM200CE24T</Reference>\n\
         \x20       <DigitalInputs>\n\
         {dis}\
         \x20       </DigitalInputs>\n\
         \x20       <DigitalOutputs>\n\
         {dos}\
         \x20       </DigitalOutputs>\n\
         \x20     </Cpu>\n\
         \x20   </Plc>\n\
         \x20 </HardwareConfiguration>\n\
         </ProjectDescriptor>\n"
    )
}

fn create_new_project(root: &Path) -> Result<Option<PathBuf>, String> {
    println!("\n— Crear proyecto .smbp nuevo —");
    let raw_name = match read_line("Nombre del proyecto [Enter = proyecto_nuevo]: ") {
        Some(s) if !s.is_empty() => s,
        Some(_) => "proyecto_nuevo".into(),
        None => return Ok(None),
    };
    let file_stem = sanitize_filename(raw_name.strip_suffix(".smbp").unwrap_or(&raw_name));
    let default_dir = root.join("proyectos");
    let raw_dest = match read_line(&format!(
        "Carpeta o ruta donde guardarlo [Enter = {}]:\n> ",
        default_dir.display()
    )) {
        Some(s) => clean_path(&s),
        None => return Ok(None),
    };

    let target = if raw_dest.is_empty() {
        default_dir.join(format!("{file_stem}.smbp"))
    } else {
        let p = PathBuf::from(&raw_dest);
        let has_smbp_ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("smbp"))
            .unwrap_or(false);
        if has_smbp_ext {
            p
        } else {
            p.join(format!("{file_stem}.smbp"))
        }
    };

    if target.exists() {
        let ans = read_line(&format!(
            "El archivo {} ya existe. ¿Sobrescribirlo? (s/N): ",
            target.display()
        ))
        .unwrap_or_default();
        if !matches!(ans.to_ascii_lowercase().as_str(), "s" | "si" | "sí" | "y" | "yes") {
            println!("Cancelado.");
            return Ok(None);
        }
    }

    let Some(inputs) = ask_count("Entradas digitales (%I0.0..)", 14) else {
        return Ok(None);
    };
    let Some(outputs) = ask_count("Salidas digitales (%Q0.0..)", 10) else {
        return Ok(None);
    };

    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("No pude crear la carpeta {}: {e}", parent.display()))?;
        }
    }
    let project_name = target
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_stem.clone());
    let xml = new_project_xml(&project_name, &target, inputs, outputs);
    std::fs::write(&target, xml)
        .map_err(|e| format!("No pude escribir {}: {e}", target.display()))?;
    println!(
        "\nProyecto creado: {} ({inputs} entradas, {outputs} salidas)",
        target.display()
    );
    Ok(Some(target))
}

fn find_project_root() -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        candidates.extend(exe.ancestors().skip(1).map(Path::to_path_buf));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.extend(cwd.ancestors().map(Path::to_path_buf));
    }
    for dir in candidates {
        let manifest = dir.join("Cargo.toml");
        if manifest.is_file() {
            if let Ok(content) = std::fs::read_to_string(&manifest) {
                if content.contains("name = \"smbp-web\"") {
                    return Ok(dir);
                }
            }
        }
    }
    Err("No encuentro la carpeta del proyecto (Cargo.toml con smbp-web).".into())
}

fn web_bin_path(root: &Path) -> PathBuf {
    let name = if cfg!(windows) {
        "smbp-web.exe"
    } else {
        "smbp-web"
    };
    root.join("target").join("release").join(name)
}

fn ensure_web_binary(root: &Path, no_build: bool) -> Result<PathBuf, String> {
    let bin = web_bin_path(root);
    if no_build {
        if bin.is_file() {
            return Ok(bin);
        }
        return Err(format!(
            "No existe {} (quitá --no-build para compilarlo).",
            bin.display()
        ));
    }

    println!("Verificando y compilando cambios de smbp-web...");
    let status = Command::new("cargo")
        .current_dir(root)
        .args(["build", "--release", "--bin", "smbp-web"])
        .status();

    match status {
        Ok(st) if st.success() => {
            if bin.is_file() {
                Ok(bin)
            } else {
                Err(format!(
                    "La compilación terminó, pero no encuentro {}.",
                    bin.display()
                ))
            }
        }
        Ok(_) => Err(
            "No se pudo compilar smbp-web. Si hay otra ventana del simulador abierta usando smbp-web.exe, cerrala y volvé a intentarlo."
                .into(),
        ),
        Err(e) if e.kind() == io::ErrorKind::NotFound && bin.is_file() => {
            eprintln!("Aviso: cargo no está disponible; uso la última compilación existente.");
            Ok(bin)
        }
        Err(e) => Err(format!("No pude ejecutar cargo: {e}")),
    }
}

fn wait_before_exit() {
    let _ = read_line("\nPresioná Enter para cerrar.");
}

fn launch(path: &Path, root: &Path, no_build: bool) -> Result<(), String> {
    let bin = ensure_web_binary(root, no_build)?;
    println!("Abriendo {}...\n", path.display());
    let status = Command::new(&bin)
        .arg(path)
        .args(["--puerto", "0"])
        .status()
        .map_err(|e| format!("No pude iniciar {}: {e}", bin.display()))?;
    if !status.success() {
        return Err(format!(
            "smbp-web terminó con código {:?}",
            status.code()
        ));
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut file: Option<PathBuf> = None;
    let mut create_mode = false;
    let mut no_build = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                return ExitCode::SUCCESS;
            }
            "--nuevo" | "--new" => create_mode = true,
            "--no-build" => no_build = true,
            _ => file = Some(PathBuf::from(clean_path(&arg))),
        }
    }

    let result = (|| -> Result<(), String> {
        let root = find_project_root()?;
        let path = if create_mode {
            match create_new_project(&root)? {
                Some(p) => p,
                None => return Ok(()),
            }
        } else if let Some(p) = file {
            validate_path(&p)?;
            p
        } else {
            match ask_choice() {
                Choice::Open(p) => p,
                Choice::Create => match create_new_project(&root)? {
                    Some(p) => p,
                    None => return Ok(()),
                },
                Choice::Exit => return Ok(()),
            }
        };
        launch(&path, &root, no_build)
    })();

    if let Err(error) = result {
        eprintln!("Error: {error}");
        wait_before_exit();
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proyecto_nuevo_se_parsea_edita_y_configura_io() {
        let path = Path::new(r"C:\tmp\demo & prueba.smbp");
        let xml = new_project_xml("demo & prueba", path, 4, 3);
        let project = smbp::parse_str(&xml).expect("XML generado válido");
        assert_eq!(project.name, "demo & prueba");
        assert_eq!(project.pous.len(), 1);
        assert_eq!(project.rung_count(), 1);
        assert!(project.all_issues().is_empty());

        let (ins, outs) = smbp::web::read_io(&xml);
        assert_eq!(ins.len(), 4);
        assert_eq!(outs.len(), 3);
        assert_eq!(ins[0].address, "%I0.0");
        assert_eq!(outs[2].address, "%Q0.2");

        // Debe permitir colocar elementos y agregar rungs desde el editor.
        let edited = smbp::edit::apply(
            &xml,
            &smbp::edit::Op::Place {
                pou: 0,
                rung: 0,
                row: 0,
                col: 0,
                kind: "NormalContact".into(),
                descriptor: Some("%I0.0".into()),
                expression: None,
            },
        )
        .expect("se puede colocar un contacto en el proyecto nuevo");
        assert_eq!(smbp::parse_str(&edited).unwrap().pous[0].rungs[0].elements.len(), 1);

        let with_drum = smbp::edit::apply(
            &edited,
            &smbp::edit::Op::ConfigureDrum {
                address: "%DR0".into(),
                steps: 2,
                outputs: (0..16).map(|i| if i == 0 { "%M0".into() } else { String::new() }).collect(),
                masks: (0..16).map(|i| if i == 0 { 1 } else { 0 }).collect(),
            },
        )
        .expect("se puede configurar un tambor en el proyecto nuevo");
        assert_eq!(smbp::parse_str(&with_drum).unwrap().drums.len(), 1);
    }

    #[test]
    fn limpia_nombre_de_archivo() {
        assert_eq!(sanitize_filename("bomba:1/test*"), "bomba_1_test_");
        assert_eq!(sanitize_filename("   "), "proyecto_nuevo");
    }
}
