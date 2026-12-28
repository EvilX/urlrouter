//! Chooses a browser for a link. Pure: touches neither files nor the system.

use crate::config::{Config, Rule};
use crate::pattern::Pattern;
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    /// Index of the rule that matched.
    pub rule: Option<usize>,
    /// `None` when nothing matched and no default browser is set.
    pub browser: Option<String>,
}

/// The first enabled rule with a matching pattern wins. Rules of a disabled
/// browser do not count. Invalid patterns,
/// possible in a hand-edited file, never match.
pub fn decide(config: &Config, url: &Url) -> Decision {
    let matches = |text: &String| Pattern::parse(text).is_ok_and(|p| p.matches(url));
    let works = |r: &Rule| r.enabled && config.is_browser_enabled(&r.browser);
    match config.rules.iter().position(|r| works(r) && r.patterns.iter().any(matches)) {
        Some(index) => Decision { rule: Some(index), browser: Some(config.rules[index].browser.clone()) },
        None => Decision { rule: None, browser: config.default_browser.clone() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(enabled: bool, patterns: &[&str], browser: &str) -> Rule {
        Rule {
            name: browser.to_uppercase(),
            enabled,
            patterns: patterns.iter().map(|p| p.to_string()).collect(),
            browser: browser.into(),
        }
    }

    fn check(rules: Vec<Rule>, url: &str) -> Decision {
        let config = Config { default_browser: Some("default".into()), rules, ..Config::default() };
        decide(&config, &Url::parse(url).unwrap())
    }

    fn hit(rule: usize, browser: &str) -> Decision {
        Decision { rule: Some(rule), browser: Some(browser.into()) }
    }

    #[test]
    fn first_matching_rule_wins() {
        let rules = vec![rule(true, &["x.com"], "x"), rule(true, &["a.com"], "a"), rule(true, &["*.a.com"], "b")];
        assert_eq!(check(rules, "https://a.com/"), hit(1, "a"));
    }

    #[test]
    fn disabled_rule_is_skipped() {
        let rules = vec![rule(false, &["a.com"], "a"), rule(true, &["a.com"], "b")];
        assert_eq!(check(rules, "https://a.com/"), hit(1, "b"));
    }

    #[test]
    fn no_match_uses_default() {
        let decision = check(vec![rule(true, &["a.com"], "a")], "https://b.com/");
        assert_eq!(decision, Decision { rule: None, browser: Some("default".into()) });
    }

    #[test]
    fn invalid_pattern_does_not_block_the_others() {
        let rules = vec![rule(true, &["re:("], "a"), rule(true, &["re:(", "a.com"], "b")];
        assert_eq!(check(rules, "https://a.com/"), hit(1, "b"));
    }
}
