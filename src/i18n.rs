//! Every string the user sees. The match has no wildcard arm, so a missing
//! translation does not compile.

use crate::config::Language;

macro_rules! messages {
    ($($name:ident: $en:literal, $ru:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Msg { $($name),* }

        pub fn tr(lang: Language, msg: Msg) -> &'static str {
            match (lang, msg) {
                $((Language::En, Msg::$name) => $en,
                  (Language::Ru, Msg::$name) => $ru,)*
            }
        }
    };
}

/// Replaces each `{}` in turn with the next argument.
pub fn fill(template: &str, args: &[&str]) -> String {
    let mut parts = template.split("{}");
    let mut out = parts.next().unwrap_or_default().to_string();
    let mut args = args.iter();
    for part in parts {
        out.push_str(args.next().unwrap_or(&""));
        out.push_str(part);
    }
    out
}

messages! {
    // Routing
    OpenedElsewhere: "Link opened in {}", "Ссылка открыта в {}";
    NoBrowserFound: "No browser found", "Браузер не найден";
    ConfigDamaged: "Rules were not applied, the settings file is damaged: {}",
        "Правила не применены, файл настроек повреждён: {}";
    RuleBrowserUnavailable: "Rule “{}”: browser {} is unavailable",
        "Правило «{}»: браузер {} недоступен";
    DefaultBrowserUnavailable: "Default browser {} is unavailable",
        "Браузер по умолчанию {} недоступен";
    UnknownOption: "Unknown option: {}", "Неизвестный параметр: {}";
    Usage: "Usage: urlrouter [URL...]\n\nOpens each link in the browser your rules choose.\nWithout arguments, opens the settings window.",
        "Использование: urlrouter [URL...]\n\nОткрывает каждую ссылку в браузере, выбранном по правилам.\nБез аргументов открывает окно настроек.";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_placeholders_in_order() {
        assert_eq!(fill("a {} b {}", &["1", "{}"]), "a 1 b {}");
    }
}
