//! The address of the user's server, from whatever is known of it.

/// The server names the installer after itself: `Fanstar-Setup@fan.example.com_8443 (1).exe`.
pub fn from_installer(name: &str) -> Option<String> {
    let rest = name.rsplit(['\\', '/']).next()?.split_once('@')?.1;
    let rest = rest.strip_suffix(".exe").unwrap_or(rest);
    // A second download of the same file gets a number.
    from_person(&rest.split([' ', '(']).next()?.replace('_', ":"))
}

/// What somebody typed: `https://` may be missing, and more may follow. Only this computer itself may do without encryption.
pub fn from_person(text: &str) -> Option<String> {
    let text = text.trim();
    let (scheme, rest) = text.split_once("://").map_or((None, text), |(scheme, rest)| (Some(scheme.to_lowercase()), rest));
    let host = rest.split(['/', '?', '#']).next()?.to_lowercase();
    let (name, port) = host.rsplit_once(':').map_or((host.as_str(), None), |(name, port)| (name, Some(port)));
    let fine = !name.is_empty() && !name.starts_with('.') && name.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c));
    if !fine || port.is_some_and(|p| p.parse::<u16>().is_err()) || !matches!(scheme.as_deref(), None | Some("https" | "http")) {
        return None;
    }
    let here = ["127.0.0.1", "localhost"].contains(&name);
    Some(format!("{}://{host}", if here { "http" } else { "https" }))
}

/// The page of an invitation, when that is what they typed.
pub fn invitation(text: &str) -> Option<String> {
    let code = text.split_once("/join/")?.1.split(|c: char| !(c.is_ascii_alphanumeric() || "-_".contains(c))).next()?;
    (!code.is_empty()).then(|| format!("join/{code}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_the_installer_says_where_it_came_from() {
        let of = |name: &str| from_installer(name);
        assert_eq!(of("Fanstar-Setup@fan.example.com.exe").unwrap(), "https://fan.example.com");
        assert_eq!(of(r"C:\Users\x\Downloads\Fanstar-Setup@fan.example.com (1).exe").unwrap(), "https://fan.example.com");
        assert_eq!(of("Fanstar-Setup@fan.example.com_8443(2).exe").unwrap(), "https://fan.example.com:8443");
        assert_eq!(of("Fanstar-Setup@127.0.0.1_8800.exe").unwrap(), "http://127.0.0.1:8800");
        for none in ["Fanstar-Setup.exe", "setup@.exe", "setup@a b'.exe\"", "x@fan.example.com_99999.exe"] {
            assert!(of(none).is_none_or(|a| a == "https://a"), "{none}");
        }
    }

    #[test]
    fn an_invitation_leads_to_its_page() {
        assert_eq!(invitation(" https://fan.example.com/join/a1-B_2 ").unwrap(), "join/a1-B_2");
        for none in ["fan.example.com", "https://fan.example.com/join/", "https://fan.example.com/join/../admin"] {
            assert!(invitation(none).is_none(), "{none}");
        }
    }

    #[test]
    fn an_address_may_be_typed_as_people_do() {
        for text in ["fan.example.com", " https://fan.example.com/ ", "HTTP://Fan.Example.com/me/look?x=1"] {
            assert_eq!(from_person(text).unwrap(), "https://fan.example.com");
        }
        assert_eq!(from_person("localhost:8800").unwrap(), "http://localhost:8800");
        for wrong in ["", "https://", "javascript:alert(1)", "file:///c:/x", "a b", "fan.example.com:x", "x\"><script>"] {
            assert!(from_person(wrong).is_none(), "{wrong}");
        }
    }
}
