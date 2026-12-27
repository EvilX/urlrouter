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
    Glob(Regex),
}

#[derive(Debug, Clone)]
enum Kind {
    Regex(Regex),
    Address {
        host: HostMatch,
        port: Option<u16>,
        /// Matched against the path with its query; `None` accepts any path.
        path: Option<Regex>,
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
                        .is_none_or(|p| p.is_match(&url[url::Position::BeforePath..url::Position::AfterQuery]))
            }
        }
    }
}

impl HostMatch {
    fn matches(&self, host: &str) -> bool {
        match self {
            HostMatch::Exact(h) => host == h || host.strip_prefix("www.") == Some(h),
            HostMatch::Subdomains(h) => {
                host == h || host.strip_suffix(h.as_str()).is_some_and(|rest| rest.ends_with('.'))
            }
            HostMatch::Glob(regex) => regex.is_match(host),
        }
    }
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
        return Ok(HostMatch::Glob(anchored(&glob(&host.to_ascii_lowercase()))?));
    }
    let base = url::Host::parse(base).map_err(|_| PatternError::BadHost)?.to_string();
    Ok(if subdomains { HostMatch::Subdomains(base) } else { HostMatch::Exact(base) })
}

fn parse_path(path: &str) -> Result<Option<Regex>, PatternError> {
    if matches!(path, "" | "/" | "/*") {
        return Ok(None);
    }
    // Encode the path exactly as links encode theirs.
    let url = Url::parse(&format!("http://x{path}")).map_err(|_| PatternError::BadHost)?;
    let path = &url[url::Position::BeforePath..url::Position::AfterQuery];
    // `/section/*` also covers `/section` itself.
    let source = match path.strip_suffix("/*") {
        Some(section) => format!("{}(?:[/?].*)?", glob(section)),
        None => glob(path),
    };
    anchored(&source).map(Some)
}

fn glob(text: &str) -> String {
    text.split('*').map(regex::escape).collect::<Vec<_>>().join(".*")
}

fn anchored(source: &str) -> Result<Regex, PatternError> {
    Regex::new(&format!("^(?:{source})$")).map_err(|e| PatternError::BadRegex(e.to_string()))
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
