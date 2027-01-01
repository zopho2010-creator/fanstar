//! Writing down a recording: `audio/transcriptions`, as OpenAI has it and most services copy it.
use std::time::Duration;

use reqwest::{
    Method,
    multipart::{Form, Part},
};
use serde_json::Value;

use super::{Access, Trouble, client::candidates};

const PATIENCE: Duration = Duration::from_secs(45);
/// Five minutes of talking are far less.
const LONGEST: usize = 10_000;

/// Services tell the format by the ending of the name.
fn ending(mime: &str) -> &'static str {
    match mime {
        "audio/mp4" => "m4a",
        "audio/ogg" => "ogg",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        _ => "webm",
    }
}

/// Empty when nothing was said.
pub async fn transcribe(access: &Access, model: &str, mime: &str, bytes: Vec<u8>) -> Result<String, Trouble> {
    let part = Part::bytes(bytes)
        .file_name(format!("voice.{}", ending(mime)))
        .mime_str(mime)
        .map_err(|e| Trouble::new("api_refused", e.to_string()))?;
    let form = Form::new().text("model", model.to_owned()).text("response_format", "json").part("file", part);
    let request = access.request(Method::POST, "audio/transcriptions")?.multipart(form).timeout(PATIENCE);
    let response = access.send(request).await?;
    let answer: Value = serde_json::from_slice(&access.body(response, 1 << 20).await?).map_err(|_| Trouble::new("api_broken", ""))?;
    let text = answer["text"].as_str().ok_or_else(|| Trouble::new("api_broken", "no text"))?;
    Ok(text.trim().chars().take(LONGEST).collect())
}

/// One second in which nobody says anything.
fn silence() -> Vec<u8> {
    const RATE: u32 = 16_000;
    let size = RATE * 2;
    let mut out = [&b"RIFF"[..], &(36 + size).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &[1, 0, 1, 0]].concat();
    out.extend([&RATE.to_le_bytes()[..], &size.to_le_bytes(), &[2, 0, 16, 0], b"data", &size.to_le_bytes()].concat());
    out.resize(out.len() + size as usize, 0);
    out
}

/// Finds out where exactly the service is and whether the key and the model are right. Some refuse a recording without words:
/// what such a one said is returned, as nobody knows then.
pub async fn try_out(access: &mut Access, model: &str) -> Result<Option<String>, Trouble> {
    let mut last = Trouble::new("bad_address", "");
    for base in candidates(&access.base_url)? {
        access.base_url = base;
        match transcribe(access, model, "audio/wav", silence()).await {
            Ok(_) => return Ok(None),
            Err(t) if t.reason == "api_refused" => return Ok(Some(t.detail)),
            Err(t) if t.reason == "no_model" => last = t,
            Err(t) => return Err(t),
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_is_a_recording_of_one_second() {
        let wav = silence();
        let number = |at: usize| u32::from_le_bytes(wav[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((wav.len(), number(4), number(40)), (32_044, wav.len() - 8, wav.len() - 44));
        assert_eq!((&wav[36..40], number(24), number(28)), (&b"data"[..], 16_000, 32_000));
    }
}
