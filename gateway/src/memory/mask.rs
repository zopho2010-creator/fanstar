//! Keys, tokens and passwords are covered before anything is stored: a memory is read by every Bot and person it is for.
use std::sync::LazyLock;

use regex::Regex;

const COVER: &str = "[已遮住]";

static SECRETS: LazyLock<[(Regex, String); 5]> = LazyLock::new(|| {
    // Values of a named secret: what is written after `password=`, `"api_key": "` or 密码是. A variable is not a secret.
    const NAMES: &str =
        "password|passwd|pwd|passphrase|secret|token|api[ _-]?key|access[ _-]?key|private[ _-]?key|auth[ _-]?key|密码|口令|密钥|私钥|令牌";
    let kept = format!("${{1}}{COVER}");
    [
        (r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?(?:-----END [A-Z0-9 ]*PRIVATE KEY-----|\z)".to_owned(), COVER.to_owned()),
        (
            [
                r"\b(?:sk|pk|rk)[-_][A-Za-z0-9_-]{16,}",
                r"\bgh[pousr]_[A-Za-z0-9]{20,}",
                r"\bgithub_pat_[A-Za-z0-9_]{20,}",
                r"\bglpat-[A-Za-z0-9_-]{16,}",
                r"\bnpm_[A-Za-z0-9]{30,}",
                r"\bxox[abeoprs]-[A-Za-z0-9-]{10,}",
                r"\b(?:AKIA|ASIA|LTAI|AKID)[A-Za-z0-9]{12,}",
                r"\bAIza[A-Za-z0-9_-]{30,}",
                r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]*",
            ]
            .join("|"),
            COVER.to_owned(),
        ),
        (r#"(?i)(\bauthorization["']?\s*[:=]\s*["']?(?:bearer|basic|token)\s+|\bbearer\s+)[A-Za-z0-9._~+/=-]{20,}"#.to_owned(), kept.clone()),
        (r"(://[^\s:/@]*:)[^\s@/]+@".to_owned(), format!("{kept}@")),
        (format!(r#"(?i)((?:{NAMES})["'`]?\s*(?:[:：=]|=>|是|为)\s*["'`]?)[^\s"'`，。；、,;)}}\]$<{{\[\p{{Han}}][^\s"'`，。；、,;)}}\]\p{{Han}}]{{3,}}"#), kept),
    ]
    .map(|(pattern, cover)| (Regex::new(&pattern).expect("a fixed pattern"), cover))
});

pub fn mask(text: &str) -> String {
    SECRETS.iter().fold(text.to_owned(), |text, (secret, cover)| secret.replace_all(&text, cover.as_str()).into_owned())
}

#[cfg(test)]
mod tests {
    use super::mask;

    #[test]
    fn secrets_are_covered_and_nothing_else() {
        let covered = [
            "部署用 sk-test-0123456789abcdefghij，别外传",
            "token ghp_0123456789abcdefghijABCDEFGHIJ012345", // gitleaks:allow
            "Authorization: Bearer abcdef0123456789.abcdef",
            "postgres://fan:hunter2@127.0.0.1/fan",
            "DB_PASSWORD=hunter2!",
            "\"api_key\": \"0123abcd\"",
            "后台密码是 Abc12345，",
            "密码：hunter2",
            "-----BEGIN OPENSSH PRIVATE KEY-----\nabc\ndef\n-----END OPENSSH PRIVATE KEY-----", // gitleaks:allow
            "-----BEGIN RSA PRIVATE KEY-----\nabc",                                             // cut off
        ];
        for text in covered {
            let masked = mask(text);
            assert!(masked.contains("[已遮住]"), "{text}");
            for secret in ["sk-test", "ghp_", "abcdef0123", "hunter2", "0123abcd", "Abc12345", "abc\n"] {
                assert!(!masked.contains(secret), "{masked}");
            }
        }
        assert_eq!(mask("postgres://fan:hunter2@127.0.0.1/fan"), "postgres://fan:[已遮住]@127.0.0.1/fan");
        assert_eq!(mask("密码：hunter2，每月换"), "密码：[已遮住]，每月换");
        for text in [
            "密码是每个月换一次的",
            "上下文 max_tokens: 4000",
            "PASSWORD=$SECRET",
            "用 https://example.com:8443/a 打开",
            "关键是先跑测试",
            "密钥放在 .env 里",
            "用 Bearer authentication 登录",
        ] {
            assert_eq!(mask(text), text);
        }
    }
}
