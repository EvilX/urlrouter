//! Link patterns: `example.com`, `*.example.com`, `host/path/*`, `re:<regex>`.

use regex::Regex;
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternError {
    Empty,
    BadHost,
    BadRegex(String),
}

#[derive(Debug, Clone)]
enum HostMatch {
    /// The host itself and its `www.` variant.
    Exact(String),
    /// The host itself and everything below it.
    Subdomains(String),
    Glob(String),
}

/// A path with its query, where `*` stands for any text.
#[derive(Debug, Clone)]
enum PathMatch {
    Glob(String),
    /// `/section/*`: the section itself and everything below it.
    Section(String),
}

#[derive(Debug, Clone)]
enum Kind {
    Regex(Regex),
    Address {
        host: HostMatch,
        port: Option<u16>,
        /// `None` accepts any path.
        path: Option<PathMatch>,
    },
}

#[derive(Debug, Clone)]
pub struct Pattern(Kind);

impl Pattern {
    pub fn parse(text: &str) -> Result<Pattern, PatternError> {
        let text = text.trim();
        if let Some(source) = text.strip_prefix("re:") {
            if source.is_empty() {
                return Err(PatternError::Empty);
            }
            return Regex::new(source)
                .map(|regex| Pattern(Kind::Regex(regex)))
                .map_err(|e| PatternError::BadRegex(e.to_string()));
        }

        // People paste addresses straight from the browser, scheme included.
        let address = text.split_once("://").map_or(text, |(_, rest)| rest);
        if address.is_empty() {
            return Err(PatternError::Empty);
        }
        let host_end = address.find(['/', '?']).unwrap_or(address.len());
        let (authority, path) = address.split_at(host_end);
        let (host, port) = split_port(authority)?;
        Ok(Pattern(Kind::Address {
            host: parse_host(host)?,
            port,
            path: parse_path(path)?,
        }))
    }

    pub fn matches(&self, url: &Url) -> bool {
        match &self.0 {
            Kind::Regex(regex) => regex.is_match(url.as_str()),
            Kind::Address { host, port, path } => {
                url.host_str().is_some_and(|h| host.matches(h))
                    && port.is_none_or(|p| url.port_or_known_default() == Some(p))
                    && path
                        .as_ref()
                        .is_none_or(|p| p.matches(&url[url::Position::BeforePath..url::Position::AfterQuery]))
            }
        }
    }
}

impl HostMatch {
    fn matches(&self, host: &str) -> bool {
        let host = without_root_dot(host);
        match self {
            HostMatch::Exact(h) => host == h || host.strip_prefix("www.") == Some(h),
            HostMatch::Subdomains(h) => {
                host == h || host.strip_suffix(h.as_str()).is_some_and(|rest| rest.ends_with('.'))
            }
            HostMatch::Glob(glob) => glob_matches(glob, host),
        }
    }
}

impl PathMatch {
    fn matches(&self, path: &str) -> bool {
        match self {
            PathMatch::Glob(glob) => glob_matches(glob, path),
            PathMatch::Section(section) => {
                glob_matches(section, path)
                    || ["/*", "?*"].iter().any(|rest| glob_matches(&format!("{section}{rest}"), path))
            }
        }
    }
}

/// `example.com.` is the full form of `example.com` and opens the same site.
fn without_root_dot(host: &str) -> &str {
    host.strip_suffix('.').unwrap_or(host)
}

/// Compares the whole text; `*` stands for any text. Unlike a regular
/// expression, needs no compiling, which would cost more than the rest of the
/// routing.
fn glob_matches(glob: &str, text: &str) -> bool {
    let Some((start, rest)) = glob.split_once('*') else { return glob == text };
    let (middle, end) = rest.rsplit_once('*').unwrap_or(("", rest));
    let Some(mut text) = text.strip_prefix(start).and_then(|t| t.strip_suffix(end)) else { return false };
    // The earliest place for each part leaves the most room for the next ones.
    for part in middle.split('*') {
        match text.find(part) {
            Some(at) => text = &text[at + part.len()..],
            None => return false,
        }
    }
    true
}

fn split_port(authority: &str) -> Result<(&str, Option<u16>), PatternError> {
    match authority.rsplit_once(':') {
        // A colon inside brackets belongs to an IPv6 address.
        Some((host, port)) if !port.contains(']') => {
            let port = port.parse().map_err(|_| PatternError::BadHost)?;
            Ok((host, Some(port)))
        }
        _ => Ok((authority, None)),
    }
}

fn parse_host(host: &str) -> Result<HostMatch, PatternError> {
    let (subdomains, base) = match host.strip_prefix("*.") {
        Some(base) => (true, base),
        None => (false, host),
    };
    if base.contains('*') {
        let valid = |c: char| c.is_ascii_alphanumeric() || "*.-_".contains(c);
        if !host.chars().all(valid) {
            return Err(PatternError::BadHost);
        }
        return Ok(HostMatch::Glob(without_root_dot(host).to_ascii_lowercase()));
    }
    let base = url::Host::parse(base).map_err(|_| PatternError::BadHost)?.to_string();
    let base = without_root_dot(&base).to_string();
    Ok(if subdomains { HostMatch::Subdomains(base) } else { HostMatch::Exact(base) })
}

fn parse_path(path: &str) -> Result<Option<PathMatch>, PatternError> {
    if matches!(path, "" | "/" | "/*") {
        return Ok(None);
    }
    // Encode the path exactly as links encode theirs.
    let url = Url::parse(&format!("http://x{path}")).map_err(|_| PatternError::BadHost)?;
    let path = &url[url::Position::BeforePath..url::Position::AfterQuery];
    Ok(Some(match path.strip_suffix("/*") {
        Some(section) => PathMatch::Section(section.to_string()),
        None => PathMatch::Glob(path.to_string()),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(pattern: &str, url: &str) -> bool {
        Pattern::parse(pattern).unwrap().matches(&Url::parse(url).unwrap())
    }

    #[test]
    fn host() {
        assert!(m("example.com", "https://example.com/a?b=1"));
        assert!(m("example.com", "http://WWW.Example.com/"));
        assert!(!m("example.com", "https://mail.example.com/"));
        assert!(!m("example.com", "https://notexample.com/"));
        assert!(!m("company.com", "https://company.com@evil.com/"));
    }

    /// `example.com.` is the same site, so it must not slip past a rule.
    #[test]
    fn trailing_dot_is_the_same_host() {
        for pattern in ["example.com", "*.example.com", "exam*.com", "example.com/a/*", "example.com."] {
            assert!(m(pattern, "https://example.com./a/b"), "{pattern}");
            assert!(m(pattern, "https://example.com/a/b"), "{pattern}");
        }
    }

    #[test]
    fn stars_stand_for_any_text() {
        assert!(m("git*.com", "https://github.com/"));
        assert!(!m("git*.com", "https://github.com.evil.org/"));
        assert!(m("a.com/x*z/*", "https://a.com/x/y/z/w"));
        assert!(m("a.com/x*z/*", "https://a.com/xz?q"));
        assert!(!m("a.com/x*z/*", "https://a.com/xyzw"));
        assert!(m("a.com/*.pdf", "https://a.com/b.pdf.pdf"));
        assert!(!m("a.com/*.pdf", "https://a.com/b.pdf?x"));
        assert!(m("a.com/s?q=*", "https://a.com/s?q=1"));
        assert!(!m("a.com/s?q=*", "https://a.com/sxq=1"));
    }

    #[test]
    fn subdomains() {
        assert!(m("*.example.com", "https://example.com/"));
        assert!(m("*.example.com", "https://a.b.example.com/x"));
        assert!(!m("*.example.com", "https://badexample.com/"));
    }

    #[test]
    fn path() {
        assert!(m("github.com/my-org/*", "https://github.com/my-org/repo?tab=1"));
        assert!(m("github.com/my-org/*", "https://github.com/my-org"));
        assert!(!m("github.com/my-org/*", "https://github.com/my-org-2/x"));
        assert!(!m("github.com/a", "https://github.com/a/b"));
        assert!(m("example.com/", "https://example.com/any"));
    }

    #[test]
    fn port() {
        assert!(m("localhost", "http://localhost:3000/"));
        assert!(m("localhost:3000", "http://localhost:3000/"));
        assert!(!m("localhost:3000", "http://localhost:8080/"));
    }

    #[test]
    fn default_port_is_matched_when_the_link_omits_it() {
        assert!(m("example.com:443", "https://example.com/"));
    }

    #[test]
    fn pasted_and_unicode() {
        assert!(m("https://github.com/my-org/*", "http://github.com/my-org/x"));
        assert!(m("*.пример.рф", "https://xn--e1afmkfd.xn--p1ai/"));
        assert!(m(
            "ru.wikipedia.org/wiki/Ссылка",
            "https://ru.wikipedia.org/wiki/%D0%A1%D1%81%D1%8B%D0%BB%D0%BA%D0%B0"
        ));
    }

    #[test]
    fn regex_and_errors() {
        assert!(m(r"re:^https://.*\.pdf$", "https://x.org/a.pdf"));
        assert!(matches!(Pattern::parse("  "), Err(PatternError::Empty)));
        assert!(matches!(Pattern::parse("re:("), Err(PatternError::BadRegex(_))));
        assert!(matches!(Pattern::parse("foo bar"), Err(PatternError::BadHost)));
    }
}
