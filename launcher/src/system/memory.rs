//! The memory modules and the channels they are in, for the system check.
//!
//! The modules come from the firmware's SMBIOS table (type 17). Firmware
//! names slots in many ways, so a channel is taken from the locator strings
//! only where they name one whole ("P0 CHANNEL A", "DIMM_A1",
//! "Controller1-ChannelA-DIMM0"); anything else is unknown, and an unknown
//! layout never warns. Only socketed DDR modules are judged (a soldered
//! LPDDR package can be several channels in one device).
//!
//! Ported from vodka v0.9.2 (`launcher/src-tauri/src/memory.rs`, #29 by
//! Nikita-P, GPL-3.0-or-later), its locator grammar written without regex.

/// One populated module.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Module {
    pub locator: String,
    pub bank: String,
    pub bytes: u64,
    pub memory_type: u8,
    pub form_factor: u8,
    pub array: u16,
}

/// How the modules sit in the channels.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    Unknown,
    /// One socketed module.
    Single,
    /// Several, all in this channel.
    SameChannel(usize, char),
    /// So many modules in so many channels.
    Multi(usize, usize),
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
struct Channel {
    cpu: Option<u16>,
    controller: Option<u16>,
    name: char,
}

struct Position {
    channel: Channel,
    slot: u16,
    /// A bare `A1`: not enough to advise moving a module.
    bare: bool,
    explicit: bool,
    bank_id: Option<u16>,
}

/// One locator or bank field, read whole.
#[derive(Default)]
struct Field {
    cpu: Option<u16>,
    controller: Option<u16>,
    channel: Option<char>,
    dimm: bool,
    letter: Option<char>,
    slot: Option<u16>,
}

struct Cursor<'a> {
    s: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    fn word(&mut self, w: &str) -> bool {
        let w = w.as_bytes();
        let ok = self.s.len() >= self.at + w.len()
            && self.s[self.at..self.at + w.len()].eq_ignore_ascii_case(w);
        if ok {
            self.at += w.len();
        }
        ok
    }
    fn seps(&mut self) -> usize {
        let from = self.at;
        while self.at < self.s.len() && matches!(self.s[self.at], b' ' | b'_' | b'-') {
            self.at += 1;
        }
        self.at - from
    }
    /// `0` or a number not beginning with 0.
    fn number(&mut self) -> Option<u16> {
        let from = self.at;
        while self.at < self.s.len() && self.s[self.at].is_ascii_digit() {
            self.at += 1;
        }
        let digits = &self.s[from..self.at];
        if digits.is_empty() || digits.len() > 1 && digits[0] == b'0' {
            self.at = from;
            return None;
        }
        std::str::from_utf8(digits).ok()?.parse().ok()
    }
    fn end(&self) -> bool {
        self.at == self.s.len()
    }
}

/// `[(cpu|p) N sep+] [controller N sep+] [(channel|ch) X (sep+|end)] [dimm sep*] [L? D]`, whole, any case: X one of a-d or 0-9, L one of
/// a-d, D one digit.
fn field(text: &str) -> Option<Field> {
    let mut f = Field::default();
    let mut c = Cursor {
        s: text.as_bytes(),
        at: 0,
    };
    let back = |c: &mut Cursor, at| c.at = at;
    for (prefixes, into) in [(&["cpu", "p"][..], 0), (&["controller"][..], 1)] {
        let at = c.at;
        if prefixes.iter().any(|p| c.word(p)) {
            c.seps();
            match (c.number(), c.seps()) {
                (Some(n), 1..) => {
                    *(if into == 0 {
                        &mut f.cpu
                    } else {
                        &mut f.controller
                    }) = Some(n)
                }
                _ => back(&mut c, at),
            }
        }
    }
    let at = c.at;
    if c.word("channel") || c.word("ch") {
        c.seps();
        match c.s.get(c.at).map(u8::to_ascii_lowercase) {
            Some(x @ (b'a'..=b'd' | b'0'..=b'9')) => {
                c.at += 1;
                if c.seps() > 0 || c.end() {
                    f.channel = Some(x.to_ascii_uppercase() as char);
                } else {
                    back(&mut c, at);
                }
            }
            _ => back(&mut c, at),
        }
    }
    if c.word("dimm") {
        f.dimm = true;
        c.seps();
    }
    if let Some(&b) = c.s.get(c.at)
        && matches!(b.to_ascii_lowercase(), b'a'..=b'd')
        && c.s.get(c.at + 1).is_some_and(u8::is_ascii_digit)
    {
        f.letter = Some(b.to_ascii_uppercase() as char);
        c.at += 1;
    }
    if let Some(&d) = c.s.get(c.at).filter(|d| d.is_ascii_digit()) {
        f.slot = Some(u16::from(d - b'0'));
        c.at += 1;
    }
    c.end().then_some(f)
}

fn agree<T: Eq>(left: Option<T>, right: Option<T>) -> Option<Option<T>> {
    match (left, right) {
        (Some(a), Some(b)) if a != b => None,
        (a, b) => Some(a.or(b)),
    }
}

/// `BANK N`, whole, any case.
fn bank_id(text: &str) -> Option<u16> {
    let mut c = Cursor {
        s: text.as_bytes(),
        at: 0,
    };
    if !c.word("bank") {
        return None;
    }
    c.seps();
    let n = c.number()?;
    c.end().then_some(n)
}

fn position(m: &Module) -> Option<Position> {
    let (mut cpu, mut controller, mut name, mut slot) = (None, None, None, None);
    let (mut bare, mut explicit, mut bank) = (false, false, None);
    for (is_bank, text) in [(false, m.locator.trim()), (true, m.bank.trim())] {
        if text.is_empty() {
            continue;
        }
        if is_bank && let Some(id) = bank_id(text) {
            bank = Some(id);
            continue;
        }
        let f = field(text)?;
        explicit |= f.channel.is_some();
        if !f.dimm && f.slot.is_some() {
            // Plain numbers and "Channel A 2" are no position.
            if f.letter.is_none() || text.len() != 2 {
                return None;
            }
            bare = true;
        } else if f.slot.is_none() && (f.dimm || f.channel.is_none()) {
            return None;
        }
        cpu = agree(cpu, f.cpu)?;
        controller = agree(controller, f.controller)?;
        name = agree(name, agree(f.channel, f.letter)?)?;
        slot = agree(slot, f.slot)?;
    }
    Some(Position {
        channel: Channel {
            cpu,
            controller,
            name: name?,
        },
        slot: slot?,
        bare,
        explicit,
        bank_id: bank,
    })
}

/// The channels `modules` sit in, as far as their names say.
pub fn layout(modules: &[Module]) -> Layout {
    let Some(first) = modules.first() else {
        return Layout::Unknown;
    };
    // Socketed DIMM or SODIMM of DDR to DDR5, all of one kind and array.
    if modules.iter().any(|m| {
        !matches!(m.form_factor, 0x09 | 0x0d)
            || !matches!(m.memory_type, 0x12 | 0x13 | 0x18 | 0x1a | 0x22)
            || (m.form_factor, m.memory_type, m.array)
                != (first.form_factor, first.memory_type, first.array)
    }) {
        return Layout::Unknown;
    }
    let Some(mut positions) = modules.iter().map(position).collect::<Option<Vec<_>>>() else {
        return Layout::Unknown;
    };
    let (key, reference) = (
        positions[0].channel,
        (
            positions[0].bare,
            positions[0].explicit,
            positions[0].bank_id.is_some(),
        ),
    );
    if positions.iter().any(|p| {
        p.channel.cpu.is_some() != key.cpu.is_some()
            || p.channel.controller.is_some() != key.controller.is_some()
            || p.channel.name.is_ascii_digit() != key.name.is_ascii_digit()
            || (p.bare, p.explicit, p.bank_id.is_some()) != reference
    }) {
        return Layout::Unknown;
    }
    if modules.len() == 1 {
        return if reference.0 {
            Layout::Unknown
        } else {
            Layout::Single
        };
    }
    // Slots count within a channel: the same slot twice, or two banks on one channel, leave the wiring unclear.
    positions.sort_unstable_by(|a, b| (a.channel, a.slot).cmp(&(b.channel, b.slot)));
    if positions.windows(2).any(|p| {
        p[0].channel == p[1].channel && (p[0].slot == p[1].slot || p[0].bank_id != p[1].bank_id)
    }) {
        return Layout::Unknown;
    }
    positions.dedup_by(|a, b| a.channel == b.channel);
    match positions.as_slice() {
        [p] if p.bare => Layout::Unknown,
        [p] => Layout::SameChannel(modules.len(), p.channel.name),
        _ => Layout::Multi(modules.len(), positions.len()),
    }
}

/// The populated modules of an SMBIOS table as `GetSystemFirmwareTable('RSMB')` gives it; none where any populated slot cannot be read (a
/// slot left out could make a pair look like one module).
pub fn parse_smbios(table: &[u8]) -> Vec<Module> {
    inventory(table).unwrap_or_default()
}

fn inventory(table: &[u8]) -> Option<Vec<Module>> {
    let len = u32::from_le_bytes(table.get(4..8)?.try_into().ok()?) as usize;
    let mut data = table.get(8..)?.get(..len)?;
    let mut modules = Vec::new();
    while !data.is_empty() {
        let len = usize::from(*data.get(1)?);
        if len < 4 {
            return None;
        }
        let formatted = data.get(..len)?;
        let rest = &data[len..];
        let end = rest.windows(2).position(|pair| pair == [0, 0])?;
        let strings = &rest[..end];
        data = &rest[end + 2..];
        match formatted[0] {
            127 => break,
            17 => {
                let size = u16::from_le_bytes(formatted.get(0x0c..0x0e)?.try_into().ok()?);
                if size != 0 {
                    modules.push(module(formatted, strings, size)?);
                }
            }
            _ => {}
        }
    }
    Some(modules)
}

fn module(record: &[u8], strings: &[u8], size: u16) -> Option<Module> {
    let bytes = match size {
        // An unknown size is no empty slot.
        0xffff => return None,
        0x7fff => {
            u64::from(u32::from_le_bytes(record.get(0x1c..0x20)?.try_into().ok()?) & 0x7fff_ffff)
                << 20
        }
        kib if kib & 0x8000 != 0 => u64::from(kib & 0x7fff) << 10,
        mb => u64::from(mb) << 20,
    };
    if bytes == 0 {
        return None;
    }
    let string = |index: u8| {
        if index == 0 {
            return Some(String::new());
        }
        let value = strings.split(|&b| b == 0).nth(usize::from(index - 1))?;
        let value = String::from_utf8_lossy(value);
        (!value.trim().is_empty()).then(|| value.trim().to_owned())
    };
    Some(Module {
        memory_type: *record.get(0x12)?,
        array: u16::from_le_bytes([*record.get(4)?, *record.get(5)?]),
        form_factor: *record.get(0x0e)?,
        locator: string(*record.get(0x10)?)?,
        bank: string(*record.get(0x11)?)?,
        bytes,
    })
}

/// This PC's modules (none where Windows gives no table).
#[cfg(windows)]
pub fn detect() -> Vec<Module> {
    use windows::Win32::System::SystemInformation::{GetSystemFirmwareTable, RSMB};
    // SAFETY: the size query passes no buffer; the second call writes into one of the size the first returned.
    let size = unsafe { GetSystemFirmwareTable(RSMB, 0, None) };
    if size == 0 {
        return Vec::new();
    }
    let mut table = vec![0u8; size as usize];
    // SAFETY: as above.
    let written = unsafe { GetSystemFirmwareTable(RSMB, 0, Some(table.as_mut_slice())) };
    if written == 0 || written as usize > table.len() {
        return Vec::new();
    }
    table.truncate(written as usize);
    parse_smbios(&table)
}

#[cfg(not(windows))]
pub fn detect() -> Vec<Module> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ddr4(locator: &str, bank: &str) -> Module {
        Module {
            locator: locator.into(),
            bank: bank.into(),
            bytes: 8 << 30,
            memory_type: 0x1a,
            form_factor: 0x09,
            array: 1,
        }
    }

    #[test]
    fn channels_are_read_from_names_that_say_them() {
        let two = [
            ddr4("DIMM 0", "P0 CHANNEL A"),
            ddr4("DIMM 0", "P0 CHANNEL B"),
        ];
        assert_eq!(layout(&two), Layout::Multi(2, 2));
        let same = [
            ddr4("DIMM 0", "P0 CHANNEL A"),
            ddr4("DIMM 1", "P0 CHANNEL A"),
        ];
        assert_eq!(layout(&same), Layout::SameChannel(2, 'A'));
        assert_eq!(
            layout(&[
                ddr4("Controller1-ChannelA-DIMM0", "BANK 0"),
                ddr4("Controller1-ChannelB-DIMM0", "BANK 0")
            ]),
            Layout::Multi(2, 2)
        );
        assert_eq!(
            layout(&[ddr4("DIMM_A1", ""), ddr4("DIMM_B1", "")]),
            Layout::Multi(2, 2)
        );
        assert_eq!(layout(&[ddr4("DIMM_A1", "")]), Layout::Single);
    }

    #[test]
    fn names_that_say_no_channel_or_other_kinds_are_unknown() {
        // Bare numbers, a bare A1 alone, "Channel A 2", mixed kinds.
        assert_eq!(
            layout(&[ddr4("DIMM 1", "BANK 0"), ddr4("DIMM 2", "BANK 1")]),
            Layout::Unknown
        );
        assert_eq!(layout(&[ddr4("A1", "")]), Layout::Unknown);
        assert_eq!(layout(&[ddr4("Channel A 2", "")]), Layout::Unknown);
        let mut soldered = ddr4("DIMM_A1", "");
        soldered.memory_type = 0x23;
        assert_eq!(layout(&[soldered]), Layout::Unknown);
        assert_eq!(layout(&[]), Layout::Unknown);
        // The same slot twice.
        assert_eq!(
            layout(&[ddr4("DIMM_A1", ""), ddr4("DIMM_A1", "")]),
            Layout::Unknown
        );
    }

    #[test]
    fn the_firmware_table_gives_its_populated_modules() {
        // Header (8 bytes) and one type 17 record of 0x22 bytes with two strings, an empty slot, the end record.
        let record = |size: u16, locator: u8| {
            let mut r = vec![0u8; 0x22];
            r[0] = 17;
            r[1] = 0x22;
            r[4] = 1;
            r[0x0c..0x0e].copy_from_slice(&size.to_le_bytes());
            r[0x0e] = 0x09;
            r[0x10] = locator;
            r[0x11] = 2;
            r[0x12] = 0x1a;
            r
        };
        let mut body = record(8192, 1);
        body.extend(b"DIMM_A1\0BANK 0\0\0");
        body.extend(record(0, 0));
        body.extend(b"\0\0");
        body.extend([127, 4, 0, 0, 0, 0]);
        let mut table = vec![0, 3, 3, 0];
        table.extend((body.len() as u32).to_le_bytes());
        table.extend(&body);
        let modules = parse_smbios(&table);
        assert_eq!(modules.len(), 1);
        assert_eq!(
            (
                modules[0].locator.as_str(),
                modules[0].bank.as_str(),
                modules[0].bytes
            ),
            ("DIMM_A1", "BANK 0", 8 << 30)
        );
        assert!(parse_smbios(&table[..20]).is_empty());
    }
}
