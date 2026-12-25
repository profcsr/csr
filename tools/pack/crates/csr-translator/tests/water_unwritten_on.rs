//! `LARP_WATER_UNWRITTEN=1` (`csr_translator::emit::by_hash`, `Lower::water_ray_valid`): the
//! title's water reflection resolve (its container at `LARP_WATER_RESOLVE_CONTAINER`) translates
//! with a ray ID check at each of its ten fallback taps, and the DXIL validator (when there is
//! one) takes it. The switch is read once per process, so the test runs itself twice, with the
//! switch and without, and compares the two (with dxc on the PATH): at least ten integer texel
//! reads more with it (the ten checks; the guided taps' own reads of the ray ID are integer reads
//! with it too, one declaration of that view), and the same bindings.

use csr_translator::emit;

const CHILD: &str = "LARP_WATER_UNWRITTEN_CHILD";

/// Translates the container as the layer does on the user's RX 6700 XT and says what the test
/// compares: the integer texel reads in the DXIL and the program's bindings.
fn translated(bytes: &[u8]) -> (usize, String) {
    emit::set_host_amd(true);
    emit::set_host_rdna2(true);
    emit::set_host_amd_arch(emit::amd_arch_of(0x73df));
    emit::set_host_nvidia(false);
    emit::set_host_max_wave(64);
    let mut s = emit::translate(bytes).expect("translates");
    match emit::validator::Validator::load(emit::validator::Validator::default_path().as_deref()) {
        Ok(mut v) => v.validate(&mut s.dxil).expect("the DXIL validator takes it"),
        Err(e) => eprintln!("no DXIL validator ({e}): not validated"),
    }
    // The calls, in dxc's listing of the module (none without dxc).
    let listing = std::process::Command::new("dxc")
        .arg("-dumpbin")
        .arg({
            let path = std::env::temp_dir().join(format!("csr-water-unwritten-{}.dxil", std::process::id()));
            std::fs::write(&path, &s.dxil).expect("write the DXIL");
            path
        })
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let _ = std::fs::remove_file(std::env::temp_dir().join(format!("csr-water-unwritten-{}.dxil", std::process::id())));
    let int_reads = listing.as_deref().map_or(usize::MAX, |l| l.lines().filter(|l| l.contains("call %dx.types.ResRet.i32 @dx.op.textureLoad.i32(")).count());
    (int_reads, format!("{:?} {:?} {:?}", s.user_data, s.samplers, s.root_srvs))
}

#[test]
fn the_fallback_taps_check_the_ray_id() {
    let Some(path) = std::env::var_os("LARP_WATER_RESOLVE_CONTAINER") else {
        eprintln!("LARP_WATER_RESOLVE_CONTAINER not set: skipped");
        return;
    };
    let bytes = std::fs::read(&path).expect("the container");
    if std::env::var_os(CHILD).is_some() {
        let (reads, bindings) = translated(&bytes);
        println!("READS={reads}");
        println!("BINDINGS={bindings}");
        return;
    }
    let run = |on: bool| {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child.args(["--exact", "the_fallback_taps_check_the_ray_id", "--nocapture"]).env(CHILD, "1");
        if on {
            child.env("LARP_WATER_UNWRITTEN", "1");
        } else {
            child.env_remove("LARP_WATER_UNWRITTEN");
        }
        let out = child.output().expect("the test again");
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{text}{}", String::from_utf8_lossy(&out.stderr));
        let field = |name: &str| text.lines().find_map(|l| l.strip_prefix(name)).unwrap_or_else(|| panic!("{name} in {text}")).to_owned();
        (field("READS=").parse::<usize>().unwrap(), field("BINDINGS="))
    };
    let (off, off_bindings) = run(false);
    let (on, on_bindings) = run(true);
    eprintln!("integer texel reads: {off} without, {on} with");
    if off != usize::MAX {
        assert!(on >= off + 10, "one ray ID read at each fallback tap");
    }
    assert_eq!(on_bindings, off_bindings, "the same bindings");
}
