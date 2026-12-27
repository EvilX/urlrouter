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

    // Window
    Browsers: "Browsers", "Браузеры";
    Rules: "Rules", "Правила";
    MainMenu: "Main Menu", "Главное меню";
    LanguageMenu: "Language", "Язык";
    RestoreSystemBrowser: "Restore Previous System Browser", "Вернуть прежний системный браузер";
    SystemBrowserRestored: "System browser is now {}", "Системный браузер теперь {}";
    About: "About URL Router", "О программе URL Router";
    AboutText: "Opens each link in the browser your rules choose.",
        "Открывает каждую ссылку в браузере, выбранном по правилам.";
    NotSystemBrowser: "URL Router does not receive links yet",
        "URL Router пока не получает ссылки";
    SetAsSystemBrowser: "Set as System Browser", "Сделать системным браузером";
    ActionFailed: "Could not apply the change: {}", "Не удалось применить изменение: {}";
    DamagedTitle: "Settings File Is Damaged", "Файл настроек повреждён";
    OpenFile: "Open File", "Открыть файл";
    StartOver: "Start Over", "Начать заново";
    StartOverHint: "Starting over keeps a copy of the damaged file next to it.",
        "Если начать заново, копия повреждённого файла останется рядом.";
    Cancel: "Cancel", "Отмена";
    Save: "Save", "Сохранить";
    Delete: "Delete", "Удалить";
    Edit: "Edit", "Изменить";
    Name: "Name", "Название";

    // Browsers
    BrowsersHint: "Links that match no rule open in the selected browser.",
        "Ссылки, не подошедшие ни под одно правило, открываются в выбранном браузере.";
    Default: "Default", "По умолчанию";
    AddBrowser: "Add Browser", "Добавить браузер";
    EditBrowser: "Edit Browser", "Изменить браузер";
    Command: "Command", "Команда";
    CommandHint: "%u is replaced with the link, for example: google-chrome --profile-directory=Work %u",
        "Вместо %u подставляется ссылка, например: google-chrome --profile-directory=Work %u";
    CommandSyntax: "The command has an unclosed quote.", "В команде не закрыта кавычка.";
    CommandEmpty: "The command must start with a program.", "Команда должна начинаться с программы.";
    CommandLoop: "This command would send the link back to URL Router.",
        "Эта команда вернёт ссылку обратно в URL Router.";
    IconField: "Icon name or file", "Имя значка или файл";
    ChooseFile: "Choose File", "Выбрать файл";
    DeleteBrowserTitle: "Delete “{}”?", "Удалить «{}»?";
    DeleteBrowserBody: "Rules that use this browser: {}. They will stay, but their links will open in the default browser.",
        "Правил с этим браузером: {}. Они останутся, но их ссылки будут открываться в браузере по умолчанию.";
    BrowserNotFound: "Browser not found", "Браузер не найден";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_placeholders_in_order() {
        assert_eq!(fill("a {} b {}", &["1", "{}"]), "a 1 b {}");
    }
}
