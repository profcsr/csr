//! `pack-compare <the game's folder, or a created-shaders.bin> --card <kind> [--threads n] [--rooted] [--out <list>]`: the binding check of
//! the translator switch. Every program of the game is translated by ours (as `csr-pack` makes the pack) and by the reference translator (as its pack tool
//! does, its replacements left out), and the binding data the renderer reads of each usual form are compared, list by list.
//!
//! Without `--rooted`, the reference translations bind everything through the tables' lists, as ours do: so both say the same of what a program
//! reads, and any list that differs is a mismatch to explain. With `--rooted`, the reference's are as its pack has them (views through the root
//! signature), which differ by design in the lists of registers taken out of the tables.
//!
//! The renderer reads all lists but three (the console's samplers, the counts for a log, the constant reads): those count apart. A program
//! one translator makes and the other does not is counted too, with the reason. CPU only, nothing of the game runs; `--out` lists each
//! mismatch, whole; `--only <file>` takes the programs whose 16-digit hashes begin its lines (such a list) alone.
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use csr_pack::bindings::{FIELDS, FROM_US, Read};
use csr_pack::{Card, Stage, each, hash, of_game, reference};

/// The program whose group base the check looks at by name (gate G4: its dispatches ask 65,536 groups in x).
const BASED: u64 = 0x2561_af95_77c4_7289;

#[derive(Default)]
struct Tally {
    /// Usual forms both made, and of those the same in every list the renderer reads, and the same in all.
    both: usize,
    same: usize,
    identical: usize,
    /// Forms of which the renderer would refuse ours.
    refused: usize,
    only_ours: BTreeMap<String, usize>,
    only_theirs: BTreeMap<String, usize>,
    neither: usize,
    /// Mismatches by list, and one of each.
    by_field: BTreeMap<&'static str, usize>,
    example: BTreeMap<&'static str, String>,
    /// Programs whose forms differ in the lists the renderer reads, with which.
    lines: Vec<String>,
    by_stage: BTreeMap<String, [usize; 3]>,
    ours_time: Duration,
    theirs_time: Duration,
    based: Vec<String>,
}

fn first_reason(why: &str) -> String {
    let w: String = why.chars().filter(|c| !c.is_ascii_digit()).collect();
    w.chars().take(110).collect()
}

fn shown(r: &Read, field: &str) -> String {
    full(r, field).chars().take(300).collect()
}

/// A list of `r` as it stands, whole (for `--out`).
fn full(r: &Read, field: &str) -> String {
    let s = match field {
        "stage" => format!("{}", r.stage),
        "words" => format!("{:?}", r.words),
        "console_samplers" => format!("{:?}", r.console_samplers),
        "static_samplers" => format!("{:?}", r.static_samplers),
        "root_cbvs" => format!("{:?}", r.root_cbvs),
        "root_srvs" => format!("{:?}", r.root_srvs),
        "root_uavs" => format!("{:?}", r.root_uavs),
        "indexed" => format!("{:?}", r.indexed),
        "halves" => format!("{:?}", r.halves),
        "log_counts" => format!("{:?}", r.log_counts),
        "constant_reads" => format!("{:?}", r.constant_reads),
        "slot_views" => format!("{:?}", r.slot_views),
        "taken_cbvs" => format!("{:?}", r.taken_cbvs),
        "taken_srvs" => format!("{:?}", r.taken_srvs),
        "table_srvs" => format!("{:?}", r.table_srvs),
        "bundle" => format!("{}", r.bundle),
        "samplers" => format!("{:?}", r.samplers),
        "table_uavs" => format!("{:?}", r.table_uavs),
        "flags" => format!("{}", r.flags),
        _ => format!("{}", r.shift_base),
    };
    s
}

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

fn run() -> Result<(), String> {
    let mut only = None;
    let (mut files, mut threads, mut card, mut rooted, mut out, mut limit) = (Vec::new(), std::thread::available_parallelism().map_or(4, |n| n.get()), None, false, None, usize::MAX);
    let mut arguments = std::env::args().skip(1);
    while let Some(a) = arguments.next() {
        match a.as_str() {
            "--rooted" => rooted = true,
            "--threads" => threads = arguments.next().and_then(|n| n.parse().ok()).ok_or("--threads wants a number")?,
            "--limit" => limit = arguments.next().and_then(|n| n.parse().ok()).ok_or("--limit wants a number")?,
            "--card" => card = Some(arguments.next().ok_or("--card wants a kind of card")?.parse::<Card>()?),
            "--out" => out = Some(arguments.next().ok_or("--out wants a file")?),
            "--only" => {
                let list = arguments.next().ok_or("--only wants a file of hashes")?;
                let text = std::fs::read_to_string(&list).map_err(|e| format!("{list}: {e}"))?;
                only = Some(text.split_whitespace().filter_map(|w| u64::from_str_radix(w.get(..16)?, 16).ok()).collect::<std::collections::BTreeSet<u64>>());
            }
            _ => files.push(a),
        }
    }
    let usage = "pack-compare <game folder | created-shaders.bin> --card <kind> [--threads n] [--rooted] [--limit n] [--only <hashes>] [--out <list>]";
    let (Some(card), [from]) = (card, &files[..]) else { return Err(usage.to_owned()) };
    let of = |e: std::io::Error| format!("{from}: {e}");
    let began = Instant::now();
    let mut containers = if Path::new(from).is_dir() {
        of_game(from.as_ref(), threads).map_err(of)?
    } else {
        collected(&std::fs::read(from).map_err(of)?)?.into_iter().map(|c| (hash(c), c.to_vec())).collect()
    };
    if let Some(only) = &only {
        containers.retain(|c| only.contains(&c.0));
    }
    containers.truncate(limit);
    eprintln!("{} containers read in {:.0} s", containers.len(), began.elapsed().as_secs_f64());
    csr_pack::set_card(card);
    reference::set_card(card);
    std::panic::set_hook(Box::new(|_| {}));
    let tally = Mutex::new(Tally::default());
    let said = std::cell::Cell::new(0);
    let one = |n: usize| {
        let (hash, container) = (&containers[n].0, &containers[n].1[..]);
        let t = Instant::now();
        let ours = csr_pack::program(*hash, container);
        let ours_time = t.elapsed();
        let t = Instant::now();
        let theirs = reference::program(container, rooted);
        let theirs_time = t.elapsed();
        let mut tally = tally.lock().unwrap_or_else(|e| e.into_inner());
        tally.ours_time += ours_time;
        tally.theirs_time += theirs_time;
        // (A container that is no program: one row for both, its stage unknown.)
        let ours_by: Vec<(Option<Stage>, Result<Vec<u8>, String>)> = ours.into_iter().map(|m| match m {
            Ok(m) => (Some(m.stage), Ok(m.bindings)),
            Err(e) => (e.stage, Err(e.why)),
        }).collect();
        let no_program = ours_by.iter().all(|o| o.0.is_none());
        if no_program {
            match theirs.iter().find(|t| t.1.is_ok()) {
                Some(t) => *tally.only_theirs.entry(format!("{:?}: {}", t.0, first_reason(ours_by[0].1.as_ref().err().map_or("", |s| s)))).or_default() += 1,
                None => tally.neither += 1,
            }
            return;
        }
        for (stage, mine) in ours_by {
            let stage = stage.expect("a program");
            let row = tally.by_stage.entry(format!("{stage:?}")).or_default();
            let theirs = theirs.iter().find(|t| t.0 == stage).map(|t| t.1.clone()).unwrap_or_else(|| Err("no such form".to_owned()));
            match (mine, theirs) {
                (Ok(mine), Ok(theirs)) => {
                    row[0] += 1;
                    tally.both += 1;
                    let (Ok(m), Ok(t)) = (Read::of(&mine), Read::of(&theirs)) else {
                        tally.lines.push(format!("{hash:016x} {stage:?}: unreadable binding data"));
                        continue;
                    };
                    if let Some(why) = m.refused() {
                        tally.refused += 1;
                        tally.lines.push(format!("{hash:016x} {stage:?}: the renderer would refuse ours: {why}"));
                    }
                    if *hash == BASED {
                        let base = |r: &Read| r.words.iter().any(|w| w[2] == FROM_US + csr_translator::emit::USER_GROUP_BASE);
                        tally.based.push(format!("{hash:016x} {stage:?}: group base ours {}, reference {}", base(&m), base(&t)));
                    }
                    let differ = m.differences(&t);
                    let read: Vec<&str> = differ.iter().copied().filter(|f| FIELDS.iter().any(|g| g.0 == *f && g.1)).collect();
                    tally.identical += usize::from(differ.is_empty());
                    tally.same += usize::from(read.is_empty());
                    for f in &differ {
                        *tally.by_field.entry(f).or_default() += 1;
                        tally.example.entry(f).or_insert_with(|| format!("{hash:016x} {stage:?}\n      ours    {}\n      ref     {}", shown(&m, f), shown(&t, f)));
                    }
                    if !read.is_empty() {
                        let r = tally.by_stage.entry(format!("{stage:?}")).or_default();
                        r[1] += 1;
                        let detail: Vec<String> = read.iter().map(|f| format!("{f}: ours {} / reference {}", full(&m, f), full(&t, f))).collect();
                        tally.lines.push(format!("{hash:016x} {stage:?}: {}", detail.join("; ")));
                    }
                }
                (Ok(_), Err(why)) => {
                    row[2] += 1;
                    *tally.only_ours.entry(format!("{stage:?}: {}", first_reason(&why))).or_default() += 1;
                }
                (Err(why), Ok(_)) => {
                    *tally.only_theirs.entry(format!("{stage:?}: {}", first_reason(&why))).or_default() += 1;
                    tally.lines.push(format!("{hash:016x} {stage:?}: only the reference made: {why}"));
                }
                (Err(_), Err(_)) => tally.neither += 1,
            }
        }
    };
    each(containers.len(), threads, &one, &|done| {
        if 20 * done / containers.len().max(1) > said.replace(20 * done / containers.len().max(1)) {
            eprintln!("{done} of {}, {:.0} s", containers.len(), began.elapsed().as_secs_f64());
        }
    })
    .map_err(|e| e.to_string())?;
    let t = tally.into_inner().unwrap_or_else(|e| e.into_inner());

    println!("pack-compare: card {card}, reference {} ({} containers, {:.0} s)", if rooted { "as its pack binds (rooted)" } else { "bound through the lists, as ours" }, containers.len(), began.elapsed().as_secs_f64());
    println!("translator time on all threads: ours {:.0} s, reference {:.0} s", t.ours_time.as_secs_f64(), t.theirs_time.as_secs_f64());
    println!("usual forms both made: {}; the same in every list the renderer reads: {}; MISMATCHES: {}; identical in all lists: {}", t.both, t.same, t.both - t.same, t.identical);
    println!("ours the renderer would refuse: {}", t.refused);
    for (stage, [both, differ, only]) in &t.by_stage {
        println!("  {stage}: both {both}, mismatched {differ}, only ours {only}");
    }
    println!("lists that differ (forms; * = the renderer reads it):");
    for (f, n) in &t.by_field {
        let read = FIELDS.iter().any(|g| g.0 == *f && g.1);
        println!("  {}{f}: {n}, such as {}", if read { "*" } else { " " }, t.example[f]);
    }
    println!("only ours made: {}", t.only_ours.values().sum::<usize>());
    t.only_ours.iter().for_each(|(why, n)| println!("  {n}: reference: {why}"));
    println!("only the reference made: {}", t.only_theirs.values().sum::<usize>());
    t.only_theirs.iter().for_each(|(why, n)| println!("  {n}: ours: {why}"));
    println!("neither made: {}", t.neither);
    t.based.iter().for_each(|b| println!("{b}"));
    if let Some(out) = out {
        let mut f = std::fs::File::create(&out).map_err(|e| format!("{out}: {e}"))?;
        let mut lines = t.lines;
        lines.sort();
        for l in lines {
            writeln!(f, "{l}").map_err(|e| format!("{out}: {e}"))?;
        }
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            std::process::ExitCode::FAILURE
        }
    }
}
