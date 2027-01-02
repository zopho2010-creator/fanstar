//! The words in a document somebody sent: text, Word, PowerPoint, Excel and PDF. Nobody knows who made such a file, so it is opened
//! in a program of its own that knows no password and no key, and that ends when it takes too long.
use std::{
    env,
    fmt::Write as _,
    io::{Cursor, Read, Write},
    process::Stdio,
    time::Duration,
};

use calamine::{Data, Reader as _};
use quick_xml::{Reader, events::Event};
use tokio::{io::AsyncWriteExt, process::Command, sync::Semaphore, time::timeout};

use super::{Fail, Res};

/// As large as what can be sent in a chat.
pub const LARGEST: i64 = 20 << 20;
/// What the gateway is called with to become that program.
pub const ARGUMENT: &str = "read-document";
const WITHIN: Duration = Duration::from_secs(40);
const MOST: usize = 8 << 20;
/// Small files can hold very much.
const UNPACKED: u64 = 64 << 20;
#[cfg(target_os = "linux")]
const MEMORY: u64 = 768 << 20;
static SLOTS: Semaphore = Semaphore::const_new(2);

fn no(why: &str) -> Fail {
    Fail::new(422, "unreadable", why)
}

/// The words of a file of this name.
pub async fn of(name: &str, bytes: Vec<u8>) -> Res<String> {
    let _slot = SLOTS.acquire().await.map_err(Fail::broken)?;
    let mut program = Command::new(env::current_exe()?);
    program.args([ARGUMENT, &ending(name)]).env_clear().kill_on_drop(true);
    program.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut program = program.spawn()?;
    let mut goes_in = program.stdin.take().ok_or_else(|| no("无法读取这个文件"))?;
    let work = async {
        let give = async move {
            let _ = goes_in.write_all(&bytes).await; // it may have given up already; then its answer says so
        };
        tokio::join!(give, program.wait_with_output()).1
    };
    let done = timeout(WITHIN, work).await.map_err(|_| no("这个文件太复杂，没有在限定时间内读完"))??;
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    match done.status.code() {
        Some(0) => Ok(said),
        Some(3) => Err(no(&said)),
        _ => Err(no("文件已损坏，或者内容太大，无法读取")),
    }
}

/// That program: the file comes in, its words or the reason why not go out.
pub fn serve(kind: &str) -> i32 {
    #[cfg(target_os = "linux")]
    {
        use rustix::process::{Resource, Rlimit, setrlimit};
        let _ = setrlimit(Resource::As, Rlimit { current: Some(MEMORY), maximum: Some(MEMORY) });
        // Where the gateway itself is given less than that, this program is ended and not the gateway.
        let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
    }
    let mut bytes = Vec::new();
    if std::io::stdin().take(LARGEST as u64 + 1).read_to_end(&mut bytes).is_err() {
        return 1;
    }
    let (code, mut said) = match words(kind, bytes) {
        Ok(text) => (0, text),
        Err(why) => (3, why),
    };
    said.truncate(said.floor_char_boundary(MOST));
    if std::io::stdout().write_all(said.as_bytes()).is_err() { 1 } else { code }
}

fn ending(name: &str) -> String {
    let ending = name.rsplit_once('.').map_or("", |(_, e)| e).to_lowercase();
    if ending.len() <= 8 && ending.bytes().all(|b| b.is_ascii_alphanumeric()) { ending } else { String::new() }
}

fn words(kind: &str, bytes: Vec<u8>) -> Result<String, String> {
    let broken = |_| "文件已损坏，或者有密码，无法读取".to_owned();
    let text = match kind {
        "docx" | "docm" => document(&bytes, |name| name == "word/document.xml").map_err(broken)?,
        "pptx" | "pptm" => document(&bytes, |name| name.starts_with("ppt/slides/slide") && name.ends_with(".xml")).map_err(broken)?,
        "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" => tables(bytes).map_err(broken)?,
        "pdf" => pages(&bytes).map_err(broken)?,
        "doc" | "ppt" | "wps" | "et" | "dps" | "rtf" | "pages" | "numbers" | "key" => {
            return Err(format!("读不了 .{kind} 文件，请对方另存为 docx、xlsx、pptx 或 PDF 再发"));
        }
        _ => written(&bytes).ok_or("这种文件里没有能读的文字")?,
    };
    if text.trim().is_empty() {
        return Err("文件里没有文字，可能是扫描件或只有图片".into());
    }
    Ok(text)
}

/// A plain text, as it is or in what Chinese Windows used to write.
fn written(bytes: &[u8]) -> Option<String> {
    if let Some((encoding, _)) = encoding_rs::Encoding::for_bom(bytes) {
        return Some(encoding.decode(bytes).0.into_owned());
    }
    if bytes.contains(&0) {
        return None;
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Some(text.to_owned());
    }
    let (text, _, wrong) = encoding_rs::GB18030.decode(bytes);
    (!wrong).then(|| text.into_owned())
}

type Broken = Box<dyn std::error::Error + Send + Sync>;

fn pages(bytes: &[u8]) -> Result<String, Broken> {
    let all = pdf_extract::extract_text_from_mem_by_pages(bytes)?;
    let mut out = String::new();
    for (i, page) in all.iter().enumerate() {
        let lines: Vec<&str> = page.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
        if !lines.is_empty() {
            write!(out, "【第 {} 页】\n{}\n\n", i + 1, lines.join("\n"))?;
        }
    }
    Ok(out)
}

fn tables(bytes: Vec<u8>) -> Result<String, Broken> {
    let mut book = calamine::open_workbook_auto_from_rs(Cursor::new(bytes))?;
    let mut out = String::new();
    for name in book.sheet_names() {
        let Ok(sheet) = book.worksheet_range(&name) else { continue }; // a chart
        if sheet.is_empty() {
            continue;
        }
        writeln!(out, "【工作表 {name}】")?;
        for (i, row) in sheet.rows().enumerate() {
            let cells: Vec<String> = row.iter().map(cell).collect();
            let line = cells.join("\t");
            if !line.trim().is_empty() {
                writeln!(out, "{}\t{}", sheet.start().map_or(0, |(row, _)| row as usize) + i + 1, line.trim_end())?;
            }
            if out.len() > MOST {
                return Ok(out);
            }
        }
        out.push('\n');
    }
    Ok(out)
}
fn cell(value: &Data) -> String {
    match value {
        Data::DateTime(at) if at.is_datetime() => {
            let (year, month, day, hour, minute, _, _) = at.to_ymd_hms_milli();
            let date = format!("{year:04}-{month:02}-{day:02}");
            if (hour, minute) == (0, 0) { date } else { format!("{date} {hour:02}:{minute:02}") }
        }
        value => value.to_string().replace(['\t', '\n', '\r'], " "),
    }
}

/// Word and PowerPoint: XML files in an archive.
fn document(bytes: &[u8], wanted: impl Fn(&str) -> bool) -> Result<String, Broken> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut names: Vec<String> = archive.file_names().flatten().filter(|n| wanted(n)).map(|n| n.into_owned()).collect();
    names.sort_by_key(|n| (n.len(), n.clone())); // slide2 before slide10
    let slides = names.iter().any(|n| n.starts_with("ppt/"));
    let (mut out, mut left) = (String::new(), UNPACKED);
    for (i, name) in names.iter().enumerate() {
        let mut xml = String::new();
        archive.by_name(name)?.take(left).read_to_string(&mut xml)?;
        left -= xml.len() as u64;
        if slides {
            writeln!(out, "【第 {} 页】", i + 1)?;
        }
        paragraphs(&xml, &mut out)?;
        out.push('\n');
    }
    Ok(out)
}
fn paragraphs(xml: &str, out: &mut String) -> Result<(), Broken> {
    let mut reader = Reader::from_str(xml);
    // Inside a text, inside how many cells, and inside how many copies for old programs.
    let (mut said, mut cells, mut old) = (false, 0, 0);
    loop {
        match reader.read_event()? {
            Event::Eof => return Ok(()),
            Event::Start(tag) => match tag.local_name().as_ref() {
                "Fallback" => old += 1,
                "t" => said = true,
                "tc" => cells += 1,
                _ => {}
            },
            Event::Empty(tag) if old == 0 => match tag.local_name().as_ref() {
                "tab" => out.push('\t'),
                "br" | "cr" => out.push(if cells > 0 { ' ' } else { '\n' }),
                _ => {}
            },
            Event::End(tag) => match tag.local_name().as_ref() {
                "Fallback" => old -= 1,
                "t" => said = false,
                "tc" => {
                    cells -= 1;
                    out.push_str("| ");
                }
                "tr" => out.push('\n'),
                "p" if old == 0 => out.push(if cells > 0 { ' ' } else { '\n' }),
                _ => {}
            },
            Event::Text(text) if said && old == 0 => out.push_str(&text.xml10_content()),
            Event::GeneralRef(mark) if said && old == 0 => match (mark.resolve_char_ref()?, &*mark) {
                (Some(c), _) => out.push(c),
                (None, "amp") => out.push('&'),
                (None, "lt") => out.push('<'),
                (None, "gt") => out.push('>'),
                (None, "quot") => out.push('"'),
                (None, "apos") => out.push('\''),
                _ => {}
            },
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packed(files: &[(&str, &str)]) -> Vec<u8> {
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in files {
            archive.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            archive.write_all(text.as_bytes()).unwrap();
        }
        archive.finish().unwrap().into_inner()
    }

    #[test]
    fn word_and_powerpoint() {
        let xml = "<w:document xmlns:w='w'><w:p><w:r><w:t>报价 A&amp;B</w:t><w:tab/><w:t>&#20803;</w:t></w:r></w:p>\
                   <w:tbl><w:tr><w:tc><w:p><w:t>名称</w:t></w:p></w:tc><w:tc><w:p><w:t>12</w:t></w:p></w:tc></w:tr></w:tbl>\
                   <w:p><w:del><w:delText>删掉的</w:delText></w:del><w:t>完</w:t></w:p></w:document>";
        assert_eq!(words("docx", packed(&[("word/document.xml", xml)])).unwrap().trim(), "报价 A&B\t元\n名称 | 12 | \n完");
        let slide = |text: &str| format!("<p:sld xmlns:p='p' xmlns:a='a'><a:p><a:t>{text}</a:t></a:p></p:sld>");
        let (two, ten) = (slide("二"), slide("十"));
        let both = words("pptx", packed(&[("ppt/slides/slide10.xml", &ten), ("ppt/slides/slide2.xml", &two)])).unwrap();
        assert!(both.find('二') < both.find('十') && both.contains("【第 2 页】"), "{both}");
        assert!(words("docx", b"no archive".to_vec()).is_err());
    }

    #[test]
    fn plain_text_and_what_cannot_be_read() {
        assert_eq!(words("csv", "名称,1".into()).unwrap(), "名称,1");
        assert_eq!(words("csv", encoding_rs::GBK.encode("名称,1").0.into_owned()).unwrap(), "名称,1");
        assert!(words("bin", vec![0, 1, 2]).is_err() && words("txt", b"  ".to_vec()).is_err());
        assert!(words("doc", vec![1]).unwrap_err().contains("另存为"));
        assert!(words("pdf", b"%PDF-1.4 nothing".to_vec()).is_err());
        assert_eq!((ending("a.b.DOCX"), ending("x.../../y"), ending("x")), ("docx".into(), String::new(), String::new()));
    }
}
