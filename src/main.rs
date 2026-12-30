mod demo;
use next_portal::{Context, Result, engine::Engine};
use std::path::Path;
fn start() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [option, path] = args.as_slice()
        && option == "--check-config"
    {
        next_portal::appdata::check(Path::new(path))?;
        println!("Configuration valide.");
        return Ok(());
    }
    let [mode, site, out, options @ ..] = args.as_slice() else {
        return Err("usage");
    };
    let once = match options {
        [] => false,
        [option] if option == "--once" => true,
        _ => return Err("usage"),
    };
    if let Ok(zone) = std::env::var("TZ")
        && !jiff::tz::TimeZone::get(&zone).is_ok_and(|tz| !tz.is_unknown())
    {
        return Err("TZ invalide");
    }
    let ctx = match mode.as_str() {
        "--demo" => demo::context(),
        "--network" => Context::network(),
        _ => return Err("usage"),
    };
    let site = Path::new(site);
    let mut engine = if let Some(appdata) = std::env::var_os("PORTAL_APPDATA") {
        Engine::managed(ctx, Path::new(out), Path::new(&appdata))?
    } else {
        Engine::open(ctx, Path::new(out))?
    };
    engine.install(site)?;
    let modules = site.join("modules");
    if once {
        let d = engine.once(&modules)?;
        let errors = d["failures"].as_object().ok_or("invalid")?.len();
        println!("Collecte terminée, {errors} source(s) en erreur.");
        if errors > 0 {
            return Err("collection");
        }
        Ok(())
    } else {
        engine.run(&modules)
    }
}
fn main() {
    std::panic::set_hook(Box::new(|_| eprintln!("Erreur interne du collecteur.")));
    if let Err(e) = start() {
        if e == "usage" {
            eprintln!(
                "next-portal (--demo | --network) SITE SORTIE [--once]\nnext-portal --check-config FICHIER"
            )
        } else {
            eprintln!("Collecteur interrompu ({e}).")
        }
        std::process::exit(1)
    }
}
