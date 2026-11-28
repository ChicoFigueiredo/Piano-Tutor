//! Embute as Lições de fábrica (`assets/licoes/**/*.toml`) no binário (ADR-0009) e a
//! identificação do build (commit do Piano Tutor, data do commit, alterações não commitadas e
//! rev da bancada-casca do `Cargo.lock`), para o titular saber exatamente o que está testando.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn coletar(dir: &Path, saida: &mut Vec<PathBuf>) {
    let Ok(entradas) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entradas.flatten() {
        let p = e.path();
        if p.is_dir() {
            coletar(&p, saida);
        } else if p.extension().is_some_and(|x| x == "toml") {
            saida.push(p);
        }
    }
}

fn git(args: &[&str], dir: &Path) -> Option<String> {
    let saida = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    if !saida.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&saida.stdout).trim().to_owned())
}

/// Rev (7 caracteres) da bancada-casca no `Cargo.lock`, ou "?" se não achar.
fn rev_da_bancada(lock: &str) -> String {
    let mut no_pacote = false;
    for linha in lock.lines() {
        if linha.starts_with("name = ") {
            no_pacote = linha == "name = \"bancada-casca\"";
        } else if no_pacote && linha.starts_with("source = ") {
            if let Some((_, hash)) = linha.trim_end_matches('"').rsplit_once('#') {
                return hash.chars().take(7).collect();
            }
            return "local".to_owned();
        } else if no_pacote && linha.starts_with("version = ") {
            // segue para a linha source
        } else if no_pacote && linha.is_empty() {
            return "local".to_owned();
        }
    }
    "?".to_owned()
}

fn identificacao_do_build(manifesto: &Path) {
    let raiz = manifesto.join("../..");
    let lock = raiz.join("Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock.display());
    println!("cargo:rerun-if-env-changed=PIANO_TUTOR_COMMIT");
    if let Some(dir_git) = git(&["rev-parse", "--absolute-git-dir"], &raiz) {
        for f in ["HEAD", "index", "packed-refs"] {
            println!("cargo:rerun-if-changed={dir_git}/{f}");
        }
        if let Some(r) = git(&["symbolic-ref", "-q", "HEAD"], &raiz) {
            let comum = git(&["rev-parse", "--git-common-dir"], &raiz).unwrap_or(dir_git.clone());
            let comum = if Path::new(&comum).is_absolute() {
                PathBuf::from(comum)
            } else {
                raiz.join(comum)
            };
            println!("cargo:rerun-if-changed={}", comum.join(r).display());
        }
    }
    let commit = std::env::var("PIANO_TUTOR_COMMIT")
        .ok()
        .filter(|c| !c.is_empty())
        .or_else(|| git(&["rev-parse", "--short=7", "HEAD"], &raiz))
        .unwrap_or_else(|| "sem-git".to_owned());
    let data = git(&["show", "-s", "--format=%cs", "HEAD"], &raiz).unwrap_or_default();
    let sujo = git(&["status", "--porcelain", "--untracked-files=no"], &raiz)
        .is_some_and(|s| !s.is_empty());
    let bancada =
        std::fs::read_to_string(&lock).map_or_else(|_| "?".to_owned(), |t| rev_da_bancada(&t));
    println!("cargo:rustc-env=PT_COMMIT={commit}");
    println!("cargo:rustc-env=PT_DATA_COMMIT={data}");
    println!("cargo:rustc-env=PT_SUJO={}", if sujo { "1" } else { "0" });
    println!("cargo:rustc-env=PT_BANCADA={bancada}");
}

fn main() {
    let manifesto = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    identificacao_do_build(&manifesto);
    let raiz = manifesto.join("../../assets/licoes");
    println!("cargo:rerun-if-changed={}", raiz.display());
    let mut arquivos = Vec::new();
    coletar(&raiz, &mut arquivos);
    arquivos.sort();
    let mut s = String::from(
        "/// Lições de fábrica embutidas: (caminho relativo, texto TOML).\n\
         pub static LICOES_EMBUTIDAS: &[(&str, &str)] = &[\n",
    );
    for a in &arquivos {
        println!("cargo:rerun-if-changed={}", a.display());
        let rel = a
            .strip_prefix(&raiz)
            .map_or_else(|_| a.display().to_string(), |r| r.display().to_string());
        let abs = a.canonicalize().unwrap_or_else(|_| a.clone());
        let _ = writeln!(
            s,
            "    ({rel:?}, include_str!({:?})),",
            abs.display().to_string()
        );
    }
    s.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR")).join("licoes_embutidas.rs");
    std::fs::write(out, s).expect("gravar licoes_embutidas.rs");
}
