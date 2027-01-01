//! A stand-in for GNU `dlltool`, which the Windows GNU toolchain needs but ships without the assembler it relies on.
//! It only does what rustc asks for: `dlltool -d in.def -D name.dll -l out.lib …` on x86-64.
//!
//! The objects are the ones GNU dlltool makes: a head with the import descriptor, one object per function, and a tail that ends
//! the tables. Their names are unique per library. (The short objects of Microsoft's format are not enough: several crates bring
//! a library for the same DLL, the linker then mixes their tables, and some functions stay without an address.)
use std::{env, error::Error, fs};

const RVA: u16 = 3;
const REL32: u16 = 4;
const TEXT: u32 = 0x6030_0020;
const DATA: u32 = 0xC000_0040;

struct Section {
    name: &'static str,
    data: Vec<u8>,
    /// Offset, symbol, type.
    relocations: Vec<(u32, u32, u16)>,
    flags: u32,
}
fn section(name: &'static str, align: u32, data: &[u8], relocations: &[(u32, u32, u16)]) -> Section {
    let kind = if name == ".text" { TEXT } else { DATA | (align.trailing_zeros() + 1) << 20 };
    Section { name, data: data.to_vec(), relocations: relocations.to_vec(), flags: kind }
}
/// A name and the section it is in, counted from 1; 0 means it comes from elsewhere.
type Symbol = (String, i16);

fn object(sections: &[Section], symbols: &[Symbol]) -> Vec<u8> {
    let (mut body, mut table) = (Vec::new(), Vec::new());
    let start = 20 + 40 * sections.len();
    for s in sections {
        let data_at = start + body.len();
        body.extend(&s.data);
        let relocations_at = start + body.len();
        for (offset, symbol, kind) in &s.relocations {
            body.extend(offset.to_le_bytes());
            body.extend(symbol.to_le_bytes());
            body.extend(kind.to_le_bytes());
        }
        let mut name = s.name.as_bytes().to_vec();
        name.resize(8, 0);
        table.extend(name);
        let at = |used: bool, at: usize| if used { at as u32 } else { 0 };
        for number in [0, 0, s.data.len() as u32, at(!s.data.is_empty(), data_at), at(!s.relocations.is_empty(), relocations_at), 0] {
            table.extend(number.to_le_bytes());
        }
        table.extend((s.relocations.len() as u32).to_le_bytes());
        table.extend(s.flags.to_le_bytes());
    }
    let mut out = Vec::new();
    out.extend(0x8664u16.to_le_bytes());
    out.extend((sections.len() as u16).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(((start + body.len()) as u32).to_le_bytes());
    out.extend((symbols.len() as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(table);
    out.extend(body);
    let mut strings = Vec::new();
    for (name, section) in symbols {
        out.extend(0u32.to_le_bytes());
        out.extend((4 + strings.len() as u32).to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(section.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        // A name that starts with a dot is only used inside this object.
        out.extend([if name.starts_with('.') { 3 } else { 2 }, 0]);
        strings.extend(name.bytes().chain([0]));
    }
    out.extend((4 + strings.len() as u32).to_le_bytes());
    out.extend(strings);
    out
}

fn even(mut bytes: Vec<u8>) -> Vec<u8> {
    if bytes.len() % 2 == 1 {
        bytes.push(0);
    }
    bytes
}

fn archive(members: &[(String, Vec<u8>, Vec<String>)]) -> Vec<u8> {
    let entry = |name: &str, data: &[u8]| {
        let mut out = format!("{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n", 0, 0, 0, 644, data.len()).into_bytes();
        out.extend(data);
        if data.len() % 2 == 1 {
            out.push(b'\n');
        }
        out
    };
    let names: Vec<&String> = members.iter().flat_map(|m| &m.2).collect();
    let index_size = 4 + 4 * names.len() + names.iter().map(|n| n.len() + 1).sum::<usize>();
    let mut at = 8 + 60 + index_size + index_size % 2;
    let (mut index, mut body) = ((names.len() as u32).to_be_bytes().to_vec(), Vec::new());
    for (name, data, symbols) in members {
        index.extend(symbols.iter().flat_map(|_| (at as u32).to_be_bytes()));
        let made = entry(&format!("{name}/"), data);
        at += made.len();
        body.extend(made);
    }
    index.extend(names.iter().flat_map(|n| n.bytes().chain([0])));
    [b"!<arch>\n".to_vec(), entry("/", &index), body].concat()
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().collect();
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).ok_or(format!("missing {flag}"));
    let (dll, out) = (value("-D")?, value("-l")?);
    let definition = fs::read_to_string(value("-d")?)?;
    // The same library always gets the same names, different ones never: FNV-1a over all of it.
    let hash = dll.bytes().chain(definition.bytes()).fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    let id = format!("{:07x}", hash >> 36);
    let (head, name_of_dll) = (format!("_head_{id}"), format!("__iname_{id}"));

    let own = |name: &str, section: i16| (name.to_owned(), section);
    let descriptor = [(0, 0, RVA), (12, 3, RVA), (16, 1, RVA)];
    let first = object(
        &[section(".idata$2", 4, &[0; 20], &descriptor), section(".idata$5", 8, &[], &[]), section(".idata$4", 8, &[], &[])],
        &[own(".hname", 3), own(".fthunk", 2), (head.clone(), 1), (name_of_dll.clone(), 0)],
    );
    let mut members = vec![(format!("{id}h.o"), first, vec![head.clone()])];

    for line in definition.lines().map(str::trim) {
        if line.is_empty() || line.starts_with("EXPORTS") || line.starts_with("LIBRARY") || line.starts_with(';') {
            continue;
        }
        let mut words = line.split_whitespace();
        let name = words.next().unwrap_or_default().trim_matches('"').to_owned();
        let rest: Vec<&str> = words.collect();
        let ordinal: Option<u16> = rest.iter().find_map(|w| w.strip_prefix('@')).and_then(|n| n.parse().ok()).filter(|_| rest.contains(&"NONAME"));
        let (entry, relocation) = match ordinal {
            Some(ordinal) => ((1u64 << 63 | u64::from(ordinal)).to_le_bytes(), vec![]),
            None => ([0; 8], vec![(0, 0, RVA)]),
        };
        let hint = even([&[0, 0], name.as_bytes(), &[0]].concat());
        let imported = format!("__imp_{name}");
        let mut sections = vec![
            section(".idata$7", 4, &[0; 4], &[(0, 1, RVA)]),
            section(".idata$5", 8, &entry, &relocation),
            section(".idata$4", 8, &entry, &relocation),
            section(".idata$6", 2, &hint, &[]),
        ];
        let mut symbols = vec![own(".name", 4), (head.clone(), 0), (imported.clone(), 2)];
        let mut found = vec![imported];
        if !rest.contains(&"DATA") {
            sections.push(section(".text", 1, &[0xff, 0x25, 0, 0, 0, 0, 0x90, 0x90], &[(2, 2, REL32)]));
            symbols.push((name.clone(), 5));
            found.push(name);
        }
        members.push((format!("{id}s{:05}.o", members.len()), object(&sections, &symbols), found));
    }

    let last = [section(".idata$4", 8, &[0; 8], &[]), section(".idata$5", 8, &[0; 8], &[]), section(".idata$7", 4, &even([dll.as_bytes(), &[0]].concat()), &[])];
    members.push((format!("{id}t.o"), object(&last, &[(name_of_dll.clone(), 3)]), vec![name_of_dll]));
    fs::write(out, archive(&members))?;
    Ok(())
}
