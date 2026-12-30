use std::{env, fmt::Write, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=src/modules");
    println!("cargo:rerun-if-changed=site/modules");
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("src/modules");
    let mut names: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_type().is_ok_and(|t| t.is_dir()) && e.path().join("connector.rs").is_file()
        })
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    names.sort();
    let mut code = String::new();
    // Inventaire de la distribution. Un répertoire retiré à chaud reste une
    // référence valide dans le YAML, sans autoriser un nom arbitraire.
    let mut distribution = Vec::new();
    for entry in fs::read_dir("site/modules").expect("modules") {
        let entry = entry.expect("dossier de module");
        if !entry.file_type().unwrap().is_dir() {
            continue;
        }
        let name = entry.file_name().into_string().unwrap();
        let raw = fs::read(entry.path().join("module.json")).expect("manifeste requis");
        let manifest: serde_json::Value = serde_json::from_slice(&raw).expect("manifeste JSON");
        distribution.push((name, manifest["url"].is_string()));
    }
    distribution.sort();
    writeln!(
        code,
        "pub const DISTRIBUTION:&[(&str,bool)]=&{distribution:?};"
    )
    .unwrap();
    let mut entries = String::new();
    let mut finishers = String::new();
    for id in names {
        assert!(
            id.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        );
        let name = id.replace('-', "_");
        let file = root.join(&id).join("connector.rs");
        if file.with_file_name("finish.rs").is_file() {
            writeln!(finishers, "({id:?},{name}::finish),").unwrap();
        }
        writeln!(code, "#[path={file:?}] pub mod {name};").unwrap();
        writeln!(
            entries,
            "Plugin{{id:{id:?},sources:{name}::SOURCES,read:{name}::read, active:{name}::active}},"
        )
        .unwrap();
    }
    writeln!(code, "pub const PLUGINS:&[Plugin]=&[{entries}];").unwrap();
    writeln!(code,"type Finisher=(&'static str,fn(&mut Value,i64));pub const FINISHERS:&[Finisher]=&[{finishers}];").unwrap();
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("registry.rs"),
        code,
    )
    .unwrap();
}
