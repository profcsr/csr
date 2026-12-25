//! csr-starter: what the native renderer needs on the player's PC, made offline before the first play. The launcher
//! runs it; by hand:
//!
//! ```text
//! csr-starter card                                         the card the native program takes, and its pack kind
//! csr-starter status  --game <folder> --native <folder>    ready=yes|no and why (exit 0 ready, 3 not ready)
//! csr-starter prepare --game <folder> --native <folder>    the PC program, then render.pack (resumable)
//!                     [--card nvidia-32|amd-64-rdna2|amd-32-rdna3|...] [--threads n] [--name <version name>]
//! ```
//!
//! It reads the game's folder and writes only into the native folder. The title's executable is found from the
//! title's own manifest ([`title`]). The pack is our translator's, as `csr-pack.exe` makes it ([`pack`]). Compiling the pipelines is the native program's own step
//! (`HUSTLER_PC_RENDER_COMPILE`), which `prepare-if-needed-native.ps1` runs after this.
//!
//! The classic program's start does the same; this one has none of its network, zip or settings
//! crates. Not here yet: the joined pipeline list (`render.pipelines`, the classic program's `pipeline_list.rs`); the native program
//! reads this PC's own list without it.
mod card;
mod pack;
mod program;
mod title;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const NOT_READY: u8 = 3;

struct Args {
    game: Option<PathBuf>,
    native: Option<PathBuf>,
    card: Option<String>,
    threads: Option<usize>,
    name: String,
}

fn parse(mut rest: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args {
        game: None,
        native: None,
        card: None,
        threads: None,
        name: String::new(),
    };
    while let Some(k) = rest.next() {
        let mut v = || rest.next().ok_or_else(|| format!("{k} wants a value"));
        match k.as_str() {
            "--game" => a.game = Some(v()?.into()),
            "--native" => a.native = Some(v()?.into()),
            "--card" => a.card = Some(v()?),
            "--threads" => a.threads = Some(v()?.parse().map_err(|_| "--threads wants a number")?),
            "--name" => a.name = v()?,
            other => return Err(format!("`{other}`?")),
        }
    }
    Ok(a)
}

/// The card's pack kind: `--card`, else the card the native program takes. Then the switch of the pixel programs whose killed
/// lanes go on (`LARP_KILLS_GO_ON`) is set for that kind as `csr-pack` sets it, before the translator reads its switches.
fn kind(asked: Option<&str>) -> Result<(csr_pack::Card, String), String> {
    let (k, card) = match asked {
        Some(asked) => (asked.parse().map_err(|why| format!("--card {asked}: {why}"))?, "asked".to_owned()),
        None => {
            let found = card::chosen(card::cards()?, switch("ADAPTER").as_deref()).ok_or("there is no graphics card")?;
            let k = card::kind(found.vendor, found.device, &found.name, switch("PACK_LANES").as_deref())?;
            (k, format!("{} ({:04x}:{:04x}, {} MiB)", found.name, found.vendor, found.device, found.memory_mib))
        }
    };
    if let Some(value) = csr_pack::kills_go_on_for(k, None, std::env::var(csr_pack::KILLS_GO_ON).ok().as_deref()) {
        // SAFETY: once, before any thread of ours is started and before the translator reads its switches.
        unsafe { std::env::set_var(csr_pack::KILLS_GO_ON, value) };
    }
    Ok((k, card))
}

fn folders(a: &Args) -> Result<(title::Title, &Path, PathBuf), String> {
    let game = a
        .game
        .as_deref()
        .ok_or("--game <the game's folder> is needed")?;
    let native = a
        .native
        .as_deref()
        .ok_or("--native <the native renderer's folder> is needed")?;
    if !native.is_dir() {
        return Err(format!("{}: no such folder", native.display()));
    }
    let t = title::find(game)?;
    let game = t
        .exe
        .parent()
        .ok_or("the executable has no folder")?
        .to_owned();
    // (Never write into the game's folder.)
    let same = |x: &Path, y: &Path| {
        x.canonicalize()
            .ok()
            .zip(y.canonicalize().ok())
            .is_some_and(|(x, y)| x.starts_with(y))
    };
    if same(native, &game) {
        return Err(
            "the native folder lies inside the game's folder: it belongs to csr's folder".into(),
        );
    }
    Ok((t, native, game))
}

fn exe_blake3(exe: &Path) -> Result<String, String> {
    let mut h = blake3::Hasher::new();
    let mut f = std::fs::File::open(exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    std::io::copy(&mut f, &mut h).map_err(|e| format!("{}: {e}", exe.display()))?;
    Ok(h.finalize().to_hex().to_string())
}

fn status(a: &Args) -> Result<bool, String> {
    let (t, native, _) = folders(a)?;
    let (k, card) = kind(a.card.as_deref())?;
    let b = pack::build(&exe_blake3(&t.exe)?, k);
    let program = native.join(program::PROGRAM).is_file();
    let key = csr_pack::key(k);
    let pack = pack::state(native, &b, &key);
    println!("card={card}");
    println!("kind={}", card::short(k));
    println!("made-for={k}");
    println!("made-with={key}");
    println!("build={}", b.split(' ').next().unwrap_or_default());
    println!("program={}", if program { "present" } else { "missing" });
    println!(
        "pack={}",
        match &pack {
            pack::State::Ready => "ready".to_owned(),
            pack::State::ByHand => "by-hand".to_owned(),
            pack::State::Missing => "missing".to_owned(),
            pack::State::Other(n) => format!("other ({n})"),
        }
    );
    let ready = program && matches!(pack, pack::State::Ready | pack::State::ByHand);
    println!("ready={}", if ready { "yes" } else { "no" });
    Ok(ready)
}

fn prepare(a: &Args) -> Result<(), String> {
    let (t, native, game) = folders(a)?;
    let (k, card) = kind(a.card.as_deref())?;
    println!("card {card}: programs for {k}");
    println!(
        "program {}",
        program::make(&t.exe, native, &a.name)?.replace('\n', "; ")
    );
    let b = pack::build(&exe_blake3(&t.exe)?, k);
    let threads = a.threads.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .saturating_sub(1)
            .max(1)
    });
    println!("pack {}", pack::make(&game, native, &b, k, threads)?);
    println!("done");
    Ok(())
}

/// An engine switch by its name `HUSTLER_<name>`, else its old name `HUSTLER_<name>` (as the native program reads them: merged-names `switches`).
fn switch(name: &str) -> Option<String> {
    std::env::var(format!("HUSTLER_{name}")).or_else(|_| std::env::var(format!("HUSTLER_{name}"))).ok()
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let what = args.next().unwrap_or_default();
    let run = || -> Result<u8, String> {
        match what.as_str() {
            "card" => {
                for (n, c) in card::cards()?.iter().enumerate() {
                    let k = card::kind(c.vendor, c.device, &c.name, switch("PACK_LANES").as_deref()).map_or_else(|why| format!("unsupported: {why}"), |k| k.to_string());
                    println!("#{} {} ({:04x}:{:04x}, {} MiB): {k}", n + 1, c.name, c.vendor, c.device, c.memory_mib);
                }
                Ok(0)
            }
            "status" => Ok(if status(&parse(args)?)? { 0 } else { NOT_READY }),
            "prepare" => prepare(&parse(args)?).map(|()| 0),
            _ => Err("csr-starter card | status --game <folder> --native <folder> | prepare --game <folder> --native <folder> [--card k] [--threads n] [--name s]".into()),
        }
    };
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(why) => {
            eprintln!("csr-starter: {why}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments() {
        let a = parse(
            [
                "--game",
                "g",
                "--native",
                "n",
                "--card",
                "amd-32",
                "--threads",
                "3",
            ]
            .map(String::from)
            .into_iter(),
        )
        .unwrap();
        assert_eq!(
            (
                a.game.unwrap(),
                a.native.unwrap(),
                a.card.unwrap(),
                a.threads
            ),
            ("g".into(), "n".into(), "amd-32".to_owned(), Some(3))
        );
        assert!(parse(["--bogus"].map(String::from).into_iter()).is_err());
        assert!(parse(["--game"].map(String::from).into_iter()).is_err());
    }

    #[test]
    fn asked_kinds() {
        assert_eq!(kind(Some("amd-64")).unwrap().0.to_string(), "amd-64-other");
        assert_eq!(kind(Some("amd-32-rdna3")).unwrap().0.to_string(), "amd-32-rdna3");
        assert_eq!(kind(Some("nvidia-32")).unwrap().0.to_string(), "nvidia-32");
        assert!(kind(Some("other-32")).is_err());
        assert!(kind(Some("nvidia-64")).is_err());
        assert!(kind(Some("x")).is_err());
    }
}
