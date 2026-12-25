//! `csr-pack <the game's folder, or a created-shaders.bin> <render.pack> --card <kind> [--threads n] [--check]`: makes the native
//! renderer's pack with our translator, and writes its key beside it (`<render.pack>.key`). `csr-pack --key --card <kind>` says the key
//! a pack made now would have, and nothing else (for the prepare step: whether the pack it has is stale).
//!
//! The kind of card: `nvidia-32`, `amd-64-rdna2`, `amd-64-rdna3`, `amd-64-rdna4`, `amd-32-<arch>` (waves of 32 on AMD's). `--check` has each
//! program looked at by Microsoft's validator (of the Windows SDK). `--missing <file>` lists every program that is not in the pack, by hash, stage
//! and reason: there is no stand-in for any (no replacement shaders), so each is for the player to know of. `--only <file>` makes the programs whose
//! 16-digit hashes begin its words alone (such a list), and `--collect <file>` writes the containers it made into a file of collected programs,
//! which a later run reads in place of the game's folder. `--kills <none | all | hashes>` says which pixel programs have their killed lanes
//! go on (`LARP_KILLS_GO_ON`, which it wins over): unset, `all` for `amd-64-rdna2` packs and none for the others ([`csr_pack::kills_go_on_for`]);
//! the key has it. CPU only: the game's files are read, nothing of the game runs.
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use csr_pack::{Card, hash, key, make, of_game};
use csr_translator::emit::validator::Validator;

/// The containers of a file of collected programs: `VICPSHD1`, then each behind its length.
fn collected(data: &[u8]) -> Result<Vec<&[u8]>, String> {
    let mut rest = data.strip_prefix(b"VICPSHD1").ok_or("no file of collected programs")?;
    let mut out = Vec::new();
    while let Some((len, behind)) = rest.split_first_chunk::<4>() {
        let Some((one, behind)) = behind.split_at_checked(u32::from_le_bytes(*len) as usize) else { break };
        out.push(one);
        rest = behind;
    }
    Ok(out)
}

/// The validator of the Windows SDK: `dxil.dll`, or the compiler, which has had it inside since.
fn validator() -> Option<PathBuf> {
    Validator::default_path().or_else(|| {
        let kits = std::fs::read_dir(r"C:\Program Files (x86)\Windows Kits\10\bin").ok()?;
        kits.flatten().map(|v| v.path().join(r"x64\dxcompiler.dll")).filter(|p| p.is_file()).max()
    })
}

const USAGE: &str = "csr-pack <game folder | created-shaders.bin> <render.pack> --card <nvidia-32 | amd-64-rdna2 | ...> [--threads n] [--check] [--missing <file>] [--only <hashes>] [--collect <file>] [--kills <none | all | hashes>]\ncsr-pack --key --card <kind> [--kills <...>]";

fn run() -> Result<(), String> {
    let (mut files, mut check, mut threads, mut card, mut only_key, mut missing) = (Vec::new(), false, std::thread::available_parallelism().map_or(4, |n| n.get()), None, false, None);
    let (mut only, mut collect, mut kills) = (None, None, None);
    let mut arguments = std::env::args().skip(1);
    while let Some(a) = arguments.next() {
        match a.as_str() {
            "--check" => check = true,
            "--key" => only_key = true,
            "--missing" => missing = Some(arguments.next().ok_or("--missing wants a file")?),
            "--only" => {
                let list = arguments.next().ok_or("--only wants a file of hashes")?;
                let text = std::fs::read_to_string(&list).map_err(|e| format!("{list}: {e}"))?;
                only = Some(text.split_whitespace().filter_map(|w| u64::from_str_radix(w.get(..16)?, 16).ok()).collect::<std::collections::BTreeSet<u64>>());
            }
            "--kills" => kills = Some(arguments.next().ok_or("--kills wants none, all or a list of hashes")?),
            "--collect" => collect = Some(arguments.next().ok_or("--collect wants a file")?),
            "--threads" => threads = arguments.next().and_then(|n| n.parse().ok()).ok_or("--threads wants a number")?,
            "--card" => card = Some(arguments.next().ok_or("--card wants a kind of card")?.parse::<Card>()?),
            _ => files.push(a),
        }
    }
    let card = card.ok_or(USAGE)?;
    if let Some(value) = csr_pack::kills_go_on_for(card, kills.as_deref(), std::env::var(csr_pack::KILLS_GO_ON).ok().as_deref()) {
        // SAFETY: before any thread of this process is started and before the translator reads its switches.
        unsafe { std::env::set_var(csr_pack::KILLS_GO_ON, value) };
    }
    if only_key {
        csr_pack::set_card(card);
        println!("{}", key(card));
        return Ok(());
    }
    let [from, to] = &files[..] else { return Err(USAGE.to_owned()) };
    let of = |e: std::io::Error| format!("{from}: {e}");
    let mut containers: Vec<(u64, Vec<u8>)> = if std::path::Path::new(from).is_dir() {
        of_game(from.as_ref(), threads).map_err(of)?
    } else {
        collected(&std::fs::read(from).map_err(of)?)?.into_iter().map(|c| (hash(c), c.to_vec())).collect()
    };
    if let Some(only) = &only {
        containers.retain(|c| only.contains(&c.0));
    }
    if let Some(file) = &collect {
        let mut bytes = b"VICPSHD1".to_vec();
        for (_, c) in &containers {
            bytes.extend((c.len() as u32).to_le_bytes());
            bytes.extend(c);
        }
        std::fs::write(file, bytes).map_err(|e| format!("{file}: {e}"))?;
    }
    let validators: Vec<Mutex<Validator>> = if check { (0..threads).map(|_| Validator::load(validator().as_deref()).map(Mutex::new)).collect::<Result<_, _>>()? } else { Vec::new() };
    let turn = AtomicUsize::new(0);
    let refused = Mutex::new(Vec::new());
    std::panic::set_hook(Box::new(|_| {}));
    let began = Instant::now();
    let (out, work) = (std::path::Path::new(to), PathBuf::from(format!("{to}.work")));
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let said = std::cell::Cell::new(0);
    let went = make(
        &containers,
        card,
        &work,
        out,
        threads,
        &|m| {
            if check {
                let v = &validators[turn.fetch_add(1, Relaxed) % validators.len()];
                // (A copy: the validator writes its own digest into what it is shown.)
                if let Err(why) = v.lock().unwrap_or_else(|e| e.into_inner()).validate(&mut m.code.clone()) {
                    refused.lock().unwrap_or_else(|e| e.into_inner()).push((m.hash, m.stage, why));
                }
            }
            Ok(())
        },
        &|done, all| {
            if 10 * done / all.max(1) > said.replace(10 * done / all.max(1)) {
                eprintln!("{done} of {all}, {:.0} s", began.elapsed().as_secs_f64());
            }
        },
    )?;
    std::fs::remove_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    println!("{}", key(card));
    println!(
        "{} containers in {:.0} s: quad {}, vertex {}, pixel {}, compute {}, mesh {} made, {} joined, {} kept from before (no replacements: every one is the game's own, translated)",
        containers.len(),
        began.elapsed().as_secs_f64(),
        went.made[0],
        went.made[1],
        went.made[2],
        went.made[3],
        went.made[4],
        went.joined,
        went.kept
    );
    let mut why: BTreeMap<&str, usize> = BTreeMap::new();
    went.missing.iter().for_each(|m| *why.entry(&m.why).or_default() += 1);
    println!("{} not made", went.missing.len());
    why.iter().for_each(|(why, n)| println!("  {n}: {why}"));
    if let Some(list) = missing {
        let lines: String = went.missing.iter().map(|m| format!("{:016x} {:?} {}\n", m.hash, m.stage, m.why)).collect();
        std::fs::write(&list, lines).map_err(|e| format!("{list}: {e}"))?;
    }
    if check {
        let refused = refused.into_inner().unwrap_or_else(|e| e.into_inner());
        println!("{} refused by the validator", refused.len());
        let mut kinds: BTreeMap<String, (usize, String)> = BTreeMap::new();
        for (hash, stage, why) in &refused {
            let first = why.lines().find(|l| l.contains("error")).or(why.lines().next()).unwrap_or_default();
            let class: String = first.chars().filter(|c| !c.is_ascii_digit()).take(150).collect();
            kinds.entry(class).or_insert_with(|| (0, format!("{hash:016x} {stage:?}: {first}"))).0 += 1;
        }
        kinds.values().for_each(|(n, one)| println!("  {n}: such as {one}"));
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
