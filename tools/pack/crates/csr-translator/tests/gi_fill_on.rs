//! `LARP_GI_DISOCCLUSION_FIX=1` (`csr_translator::emit::gi_fill`): the title's GI temporal pass
//! (its container at `LARP_GI_FILL_CONTAINER`) translates with the added code, the DXIL
//! validator (when there is one) takes it, and the program keeps its bindings. A test binary
//! of its own: the switch is read once per process.

use csr_translator::emit::{self, gi_fill};

#[test]
fn the_fix_translates_and_validates() {
    let Some(path) = std::env::var_os("LARP_GI_FILL_CONTAINER") else {
        eprintln!("LARP_GI_FILL_CONTAINER not set: skipped");
        return;
    };
    // SAFETY: the only test of this binary, before anything reads the variable.
    unsafe { std::env::set_var("LARP_GI_DISOCCLUSION_FIX", "1") };
    assert!(gi_fill::on());
    let bytes = std::fs::read(path).expect("the container");
    let c = csr_translator::Container::parse(&bytes).unwrap();
    let dxil = c.part(csr_translator::FourCC::DXIL).expect("DXIL part");
    let n = csr_translator::native_programs(dxil.data).unwrap().remove(0);
    assert!(gi_fill::applies(&n.code));
    assert_eq!(n.patched_code().len(), gi_fill::LEN + 4 * gi_fill::program().len());
    // as the layer translates on the user's RX 6700 XT (the offline audit's host)
    emit::set_host_amd(true);
    emit::set_host_rdna2(true);
    emit::set_host_amd_arch(emit::amd_arch_of(0x73df));
    emit::set_host_nvidia(false);
    emit::set_host_max_wave(64);
    let mut s = emit::translate(&bytes).expect("translates with the fix");
    eprintln!(
        "dxil {} bytes, user data {:?}, samplers {:?}, root srvs {:?}",
        s.dxil.len(),
        s.user_data,
        s.samplers,
        s.root_srvs
    );
    match emit::validator::Validator::load(emit::validator::Validator::default_path().as_deref()) {
        Ok(mut v) => v.validate(&mut s.dxil).expect("the DXIL validator takes it"),
        Err(e) => eprintln!("no DXIL validator ({e}): not validated"),
    }
}
