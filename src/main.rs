use raytracer::{Scene, render_with_progress};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

const USAGE: &str = "\
Použití: raytracer <scéna.toml> [možnosti]

Možnosti:
  -o, --output <soubor.png>  výstupní obrázek (výchozí render.png)
      --width <px>           přepíše šířku (výška se dopočítá podle poměru stran)
      --height <px>          přepíše výšku
      --samples <n>          počet vzorků na pixel
      --seed <n>             seed náhodných čísel
      --threads <n>          počet vláken (výchozí: všechna jádra)
      --no-bvh               bez akcelerační struktury (pro srovnání rychlosti)
  -q, --quiet                bez průběhu a statistik
  -h, --help                 tato nápověda";

#[derive(Debug, Default)]
struct Args {
    scene: PathBuf,
    output: PathBuf,
    width: Option<u32>,
    height: Option<u32>,
    samples: Option<u32>,
    seed: Option<u64>,
    threads: Option<usize>,
    no_bvh: bool,
    quiet: bool,
}

fn parse_number<T: std::str::FromStr>(flag: &str, value: Option<String>) -> Result<T, String> {
    let value = value.ok_or_else(|| format!("{flag} vyžaduje hodnotu"))?;
    value
        .parse()
        .map_err(|_| format!("{flag}: '{value}' není platné číslo"))
}

fn parse_args(mut it: impl Iterator<Item = String>) -> Result<Option<Args>, String> {
    let mut args = Args {
        output: PathBuf::from("render.png"),
        ..Args::default()
    };
    let mut scene = None;
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "-o" | "--output" => {
                let v = it.next().ok_or("--output vyžaduje cestu")?;
                args.output = PathBuf::from(v);
            }
            "--width" => args.width = Some(parse_number(&arg, it.next())?),
            "--height" => args.height = Some(parse_number(&arg, it.next())?),
            "--samples" => args.samples = Some(parse_number(&arg, it.next())?),
            "--seed" => args.seed = Some(parse_number(&arg, it.next())?),
            "--threads" => args.threads = Some(parse_number(&arg, it.next())?),
            "--no-bvh" => args.no_bvh = true,
            "-q" | "--quiet" => args.quiet = true,
            s if s.starts_with('-') => return Err(format!("neznámá volba {s}")),
            _ if scene.is_none() => scene = Some(PathBuf::from(arg)),
            _ => return Err(format!("nečekaný argument {arg}")),
        }
    }
    args.scene = scene.ok_or("chybí cesta ke scéně")?;
    Ok(Some(args))
}

fn run(args: Args) -> Result<(), String> {
    let mut scene = Scene::load(&args.scene).map_err(|e| e.to_string())?;

    let s = &mut scene.settings;
    match (args.width, args.height) {
        (Some(w), None) => {
            let aspect = s.height as f64 / s.width as f64;
            s.width = w;
            s.height = ((w as f64 * aspect).round() as u32).max(1);
        }
        (None, Some(h)) => {
            let aspect = s.width as f64 / s.height as f64;
            s.height = h;
            s.width = ((h as f64 * aspect).round() as u32).max(1);
        }
        (Some(w), Some(h)) => {
            s.width = w;
            s.height = h;
        }
        (None, None) => {}
    }
    if let Some(n) = args.samples {
        s.samples = n;
    }
    if let Some(seed) = args.seed {
        s.seed = seed;
    }
    scene.validate().map_err(|e| e.to_string())?;
    if args.no_bvh {
        scene.world.set_use_bvh(false);
    }

    if let Some(n) = args.threads {
        rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build_global()
            .map_err(|e| format!("nelze nastavit počet vláken: {e}"))?;
    }

    let s = &scene.settings;
    let bvh = scene.world.bvh();
    if !args.quiet {
        eprintln!(
            "scéna: {} primitiv, {} materiálů, BVH {} uzlů (hloubka {}){}",
            scene.world.primitives.len(),
            scene.world.materials.len(),
            bvh.node_count(),
            bvh.depth(),
            if args.no_bvh { " – vypnuto" } else { "" }
        );
        eprintln!(
            "render: {}×{} px, {} vzorků/px, max. {} odrazů, {} vláken",
            s.width,
            s.height,
            s.samples,
            s.max_depth,
            rayon::current_num_threads()
        );
    }

    let start = Instant::now();
    let height = s.height as usize;
    let quiet = args.quiet;
    let image = render_with_progress(&scene, |done| {
        // průběh po 5 %
        if !quiet && done * 20 / height != (done - 1) * 20 / height {
            eprint!("\r  {:3} %", done * 100 / height);
            let _ = std::io::stderr().flush();
        }
    });
    let elapsed = start.elapsed().as_secs_f64();

    image
        .save_png(&args.output, s.exposure, s.tonemap)
        .map_err(|e| format!("nelze uložit {}: {e}", args.output.display()))?;

    if !quiet {
        let paths = s.width as f64 * s.height as f64 * s.samples as f64;
        eprintln!(
            "\rhotovo za {elapsed:.2} s ({:.2} M cest/s) → {}",
            paths / elapsed.max(1e-9) / 1e6,
            args.output.display()
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    match parse_args(std::env::args().skip(1)) {
        Ok(Some(args)) => match run(args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("chyba: {e}");
                ExitCode::FAILURE
            }
        },
        Ok(None) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("chyba: {e}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}
