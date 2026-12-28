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
    LinkLoops: "Link not opened: the browser keeps sending it back to URL Router",
        "Ссылка не открыта: браузер возвращает её обратно в URL Router";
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
    ChangedOutside: "The settings file was changed elsewhere and has been reloaded. Try again.",
        "Файл настроек изменён в другом месте и перечитан. Повторите действие.";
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

    // Top bar icon
    ShowInTopBar: "Show Icon in Top Bar", "Показывать значок в верхней панели";
    ShowInTray: "Show Icon in System Tray", "Показывать значок в системном трее";
    StartAtLogin: "Start at Login", "Запускать при входе в систему";
    ControlPanel: "Control Panel", "Панель управления";
    Quit: "Quit", "Выход";
    DidNotStart: "{} did not start", "Не удалось запустить {}";

    // Browsers
    BrowsersHint: "Links that match no rule open in the selected browser. Drag browsers, or press Alt+↑ and Alt+↓, to reorder them.",
        "Ссылки, не подошедшие ни под одно правило, открываются в выбранном браузере. Порядок меняется перетаскиванием или клавишами Alt+↑ и Alt+↓.";
    Default: "Default", "По умолчанию";
    DefaultStaysEnabled: "To turn this browser off, choose another default browser first",
        "Чтобы выключить этот браузер, сначала выберите другой браузер по умолчанию";
    BrowserDisabled: "Browser is turned off", "Браузер выключен";
    AddBrowser: "Add Browser", "Добавить браузер";
    EditBrowser: "Edit Browser", "Изменить браузер";
    Command: "Command", "Команда";
    CommandHint: "%u is replaced with the link, for example: google-chrome --profile-directory=Work %u",
        "Вместо %u подставляется ссылка, например: google-chrome --profile-directory=Work %u";
    CommandSyntax: "The command has an unclosed quote.", "В команде не закрыта кавычка.";
    CommandEmpty: "The command must start with a program.", "Команда должна начинаться с программы.";
    CommandLoop: "This command would send the link back to URL Router.",
        "Эта команда вернёт ссылку обратно в URL Router.";
    CommandLinkInScript: "A link must not be part of a shell script: it could run any command. Pass it as an argument: sh -c 'firefox \"$1\"' sh %u",
        "Ссылка не должна быть частью скрипта оболочки: так она может выполнить любую команду. Передайте её аргументом: sh -c 'firefox \"$1\"' sh %u";
    IconField: "Icon name or file", "Имя значка или файл";
    ChooseFile: "Choose File", "Выбрать файл";
    DeleteBrowserTitle: "Delete “{}”?", "Удалить «{}»?";
    DeleteBrowserBody: "Rules that use this browser: {}. They will stay, but their links will open in the default browser.",
        "Правил с этим браузером: {}. Они останутся, но их ссылки будут открываться в браузере по умолчанию.";
    BrowserNotFound: "Browser not found", "Браузер не найден";

    // Rules
    RulesHint: "The first enabled rule that matches a link decides. Drag rules, or press Alt+↑ and Alt+↓, to reorder them.",
        "Срабатывает первое включённое правило, подходящее к ссылке. Порядок меняется перетаскиванием или клавишами Alt+↑ и Alt+↓.";
    NoRules: "No rules yet. Add one to open some links in another browser.",
        "Правил пока нет. Добавьте правило, чтобы открывать часть ссылок в другом браузере.";
    AddRule: "Add Rule", "Добавить правило";
    EditRule: "Edit Rule", "Изменить правило";
    DeleteRule: "Delete Rule", "Удалить правило";
    Enabled: "Enabled", "Включено";
    TestLink: "Test a link", "Проверить ссылку";
    TestMatched: "Rule “{}” → {}", "Правило «{}» → {}";
    TestDefault: "No rule matches → {}", "Ни одно правило не подходит → {}";
    TestInvalid: "This is not a web link.", "Это не веб-ссылка.";
    Patterns: "Links to match, one per line", "Подходящие ссылки, по одной на строку";
    PatternsHint: "example.com — the site\n*.example.com — the site and its subdomains\ngithub.com/my-org/* — a section of the site\nre:^https://.*\\.pdf$ — regular expression",
        "example.com — сайт\n*.example.com — сайт и его поддомены\ngithub.com/my-org/* — раздел сайта\nre:^https://.*\\.pdf$ — регулярное выражение";
    PatternBadAddress: "Line {}: not a valid address", "Строка {}: некорректный адрес";
    PatternBadRegex: "Line {}: not a valid regular expression",
        "Строка {}: некорректное регулярное выражение";
    Browser: "Browser", "Браузер";
    ChooseBrowser: "Choose a browser", "Выберите браузер";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_placeholders_in_order() {
        assert_eq!(fill("a {} b {}", &["1", "{}"]), "a 1 b {}");
    }
}
