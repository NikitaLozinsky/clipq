//! Форматы вставки и правки текста: markdown → HTML / простой текст, регистр, строки.

use crate::store::Kind;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// Как вставить запись.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PasteFmt {
    /// Как скопировано (текст + HTML, картинка, файлы).
    Original,
    /// Только простой текст, без HTML.
    Plain,
    /// Markdown → форматированный текст (HTML) + текст без разметки.
    MdRich,
    /// Markdown без разметки: голый текст без спецсимволов.
    MdStrip,
    /// Markdown как есть, со всеми спецсимволами (только text/plain).
    MdRaw,
    /// Блок кода ```…```.
    CodeBlock,
    /// В одну строку.
    OneLine,
    Upper,
    Lower,
    /// Файлы: только пути текстом.
    Paths,
    /// Файлы: только имена.
    Names,
    /// Картинка: сохранить в файл и вставить как файл.
    ImageFile,
    /// Картинка: сохранить в файл и вставить путь.
    ImagePath,
    ImageLink,
}

impl PasteFmt {
    pub fn id(self) -> &'static str {
        match self {
            PasteFmt::Original => "original",
            PasteFmt::Plain => "plain",
            PasteFmt::MdRich => "md-rich",
            PasteFmt::MdStrip => "md-strip",
            PasteFmt::MdRaw => "md-raw",
            PasteFmt::CodeBlock => "code",
            PasteFmt::OneLine => "oneline",
            PasteFmt::Upper => "upper",
            PasteFmt::Lower => "lower",
            PasteFmt::Paths => "paths",
            PasteFmt::Names => "names",
            PasteFmt::ImageFile => "image-file",
            PasteFmt::ImagePath => "image-path",
            PasteFmt::ImageLink => "image-link",
        }
    }

    pub fn from_id(s: &str) -> Option<PasteFmt> {
        Self::all().into_iter().find(|f| f.id() == s)
    }

    fn all() -> [PasteFmt; 14] {
        use PasteFmt::*;
        [Original, Plain, MdRich, MdStrip, MdRaw, CodeBlock, OneLine, Upper, Lower, Paths, Names, ImageFile, ImagePath, ImageLink]
    }

    pub fn label(self) -> &'static str {
        match self {
            PasteFmt::Original => "Как скопировано",
            PasteFmt::Plain => "Простой текст (без оформления)",
            PasteFmt::MdRich => "Markdown → форматированный текст",
            PasteFmt::MdStrip => "Markdown без разметки",
            PasteFmt::MdRaw => "Markdown как есть (со спецсимволами)",
            PasteFmt::CodeBlock => "Блоком кода ```",
            PasteFmt::OneLine => "Одной строкой",
            PasteFmt::Upper => "ВЕРХНИЙ РЕГИСТР",
            PasteFmt::Lower => "нижний регистр",
            PasteFmt::Paths => "Пути текстом",
            PasteFmt::Names => "Только имена файлов",
            PasteFmt::ImageFile => "Как файл PNG",
            PasteFmt::ImagePath => "Путь к PNG (Shift+Enter)",
            PasteFmt::ImageLink => "Ссылка Markdown (Alt+Enter)",
        }
    }

    /// Форматы, которые имеют смысл для записи.
    pub fn for_kind(kind: Kind, has_html: bool) -> Vec<PasteFmt> {
        use PasteFmt::*;
        match kind {
            Kind::Text => {
                let mut v = vec![Original];
                if has_html {
                    v.push(Plain);
                }
                v.extend([MdRich, MdStrip, MdRaw, CodeBlock, OneLine, Upper, Lower]);
                v
            }
            Kind::Image => vec![Original, ImagePath, ImageLink, ImageFile],
            Kind::Files => vec![Original, Paths, Names],
        }
    }
}

/// Текст для вставки (text/plain) и необязательный HTML.
pub struct TextOut {
    pub text: String,
    pub html: Option<String>,
}

/// Преобразовать текстовую запись для вставки.
pub fn text_for_paste(text: &str, html: Option<&str>, fmt: PasteFmt) -> TextOut {
    match fmt {
        PasteFmt::Original => TextOut { text: text.into(), html: html.map(String::from) },
        PasteFmt::MdRich => TextOut { text: md_to_plain(text), html: Some(md_to_html(text)) },
        PasteFmt::MdStrip => TextOut { text: md_to_plain(text), html: None },
        PasteFmt::CodeBlock => TextOut {
            text: format!("```\n{}\n```", text.trim_end_matches('\n')),
            html: None,
        },
        PasteFmt::OneLine => TextOut { text: one_line(text), html: None },
        PasteFmt::Upper => TextOut { text: text.to_uppercase(), html: None },
        PasteFmt::Lower => TextOut { text: text.to_lowercase(), html: None },
        _ => TextOut { text: text.into(), html: None },
    }
}

/// HTML-документ для text/html: браузеры и офис ждут кодировку.
pub fn html_document(body: &str) -> String {
    if body.trim_start().starts_with("<html") || body.contains("<meta") {
        body.to_string()
    } else {
        format!("<meta http-equiv=\"content-type\" content=\"text/html; charset=utf-8\">{body}")
    }
}

pub fn md_to_html(md: &str) -> String {
    let mut out = String::new();
    pulldown_cmark::html::push_html(&mut out, Parser::new_ext(md, Options::all()));
    out
}

/// Markdown → голый текст: без #, *, `, ссылок и т.п.; списки — с «•».
pub fn md_to_plain(md: &str) -> String {
    let mut out = String::new();
    let mut list_depth: usize = 0;
    let mut ordered: Vec<Option<u64>> = Vec::new();
    for ev in Parser::new_ext(md, Options::all()) {
        match ev {
            Event::Text(t) | Event::Code(t) | Event::InlineMath(t) | Event::DisplayMath(t) => {
                out.push_str(&t)
            }
            Event::SoftBreak | Event::HardBreak => out.push('\n'),
            Event::Rule => out.push_str("\n"),
            Event::TaskListMarker(done) => out.push_str(if done { "☑ " } else { "☐ " }),
            Event::Start(Tag::List(start)) => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                list_depth += 1;
                ordered.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                list_depth = list_depth.saturating_sub(1);
                ordered.pop();
                if list_depth == 0 {
                    out.push('\n');
                }
            }
            Event::Start(Tag::Item) => {
                out.push_str(&"  ".repeat(list_depth.saturating_sub(1)));
                match ordered.last_mut() {
                    Some(Some(n)) => {
                        out.push_str(&format!("{n}. "));
                        *n += 1;
                    }
                    _ => out.push_str("• "),
                }
            }
            Event::End(TagEnd::Item) => {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::BlockQuote(_)) => {
                if list_depth == 0 {
                    out.push_str("\n\n");
                } else if !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            Event::End(TagEnd::CodeBlock) => out.push('\n'),
            Event::End(TagEnd::TableCell) => out.push('\t'),
            Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                if out.ends_with('\t') {
                    out.pop();
                }
                out.push('\n');
            }
            Event::End(TagEnd::Table) => out.push('\n'),
            _ => {}
        }
    }
    // не больше одной пустой строки подряд
    let mut res = String::new();
    let mut blank = 0;
    for line in out.lines() {
        if line.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        res.push_str(line.trim_end());
        res.push('\n');
    }
    res.trim().to_string()
}

pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Грубое HTML → текст (для записей, где есть только HTML).
pub fn html_to_text(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Массовые правки текста.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditOp {
    Trim,
    RemoveEmptyLines,
    Upper,
    Lower,
    Capitalize,
    OneLine,
    SortLines,
    UniqueLines,
    StripMarkdown,
}

impl EditOp {
    pub const ALL: [EditOp; 9] = [
        EditOp::Trim,
        EditOp::RemoveEmptyLines,
        EditOp::Upper,
        EditOp::Lower,
        EditOp::Capitalize,
        EditOp::OneLine,
        EditOp::SortLines,
        EditOp::UniqueLines,
        EditOp::StripMarkdown,
    ];

    pub fn id(self) -> &'static str {
        match self {
            EditOp::Trim => "trim",
            EditOp::RemoveEmptyLines => "no-empty",
            EditOp::Upper => "upper",
            EditOp::Lower => "lower",
            EditOp::Capitalize => "capitalize",
            EditOp::OneLine => "oneline",
            EditOp::SortLines => "sort",
            EditOp::UniqueLines => "unique",
            EditOp::StripMarkdown => "strip-md",
        }
    }

    pub fn from_id(s: &str) -> Option<EditOp> {
        Self::ALL.into_iter().find(|o| o.id() == s)
    }

    pub fn label(self) -> &'static str {
        match self {
            EditOp::Trim => "Убрать пробелы по краям строк",
            EditOp::RemoveEmptyLines => "Удалить пустые строки",
            EditOp::Upper => "ВЕРХНИЙ РЕГИСТР",
            EditOp::Lower => "нижний регистр",
            EditOp::Capitalize => "Каждое Слово С Заглавной",
            EditOp::OneLine => "Склеить в одну строку",
            EditOp::SortLines => "Отсортировать строки",
            EditOp::UniqueLines => "Убрать повторы строк",
            EditOp::StripMarkdown => "Убрать разметку Markdown",
        }
    }

    pub fn apply(self, text: &str) -> String {
        match self {
            EditOp::Trim => text.lines().map(str::trim).collect::<Vec<_>>().join("\n").trim().to_string(),
            EditOp::RemoveEmptyLines => {
                text.lines().filter(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n")
            }
            EditOp::Upper => text.to_uppercase(),
            EditOp::Lower => text.to_lowercase(),
            EditOp::Capitalize => capitalize_words(text),
            EditOp::OneLine => one_line(text),
            EditOp::SortLines => {
                let mut v: Vec<&str> = text.lines().collect();
                v.sort_by_key(|l| l.to_lowercase());
                v.join("\n")
            }
            EditOp::UniqueLines => {
                let mut seen = std::collections::HashSet::new();
                text.lines().filter(|l| seen.insert(*l)).collect::<Vec<_>>().join("\n")
            }
            EditOp::StripMarkdown => md_to_plain(text),
        }
    }
}

fn capitalize_words(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    for c in text.chars() {
        if c.is_alphanumeric() {
            if start {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start = false;
        } else {
            out.push(c);
            start = true;
        }
    }
    out
}

/// Скомпилировать выражение один раз для всей выборки.
pub fn replacement(
    find: &str, with: &str, regex: bool, case: bool,
) -> Result<impl Fn(&str) -> (String, usize), String> {
    let pat = if regex { find.to_string() } else { regex::escape(find) };
    let re = regex::RegexBuilder::new(&pat)
        .case_insensitive(!case)
        .multi_line(true)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(move |text: &str| {
        if find.is_empty() {
            return (text.to_owned(), 0);
        }
        let n = re.find_iter(text).count();
        let out = if regex { re.replace_all(text, with) } else { re.replace_all(text, regex::NoExpand(with)) };
        (out.into_owned(), n)
    })
}

/// «12 КБ», «3,4 МБ».
/// Путь для шелла: как есть, если в нём только безопасные символы, иначе в одинарных кавычках.
pub fn shell_quote(p: &str) -> String {
    let safe = |c: char| c.is_alphanumeric() || "/._-+=:,@%~".contains(c);
    if !p.is_empty() && p.chars().all(safe) {
        p.to_string()
    } else {
        format!("'{}'", p.replace('\'', "'\\''"))
    }
}

pub fn human_size(n: i64) -> String {
    let n = n as f64;
    if n < 1024.0 {
        format!("{n} Б")
    } else if n < 1024.0 * 1024.0 {
        format!("{:.0} КБ", n / 1024.0)
    } else {
        format!("{:.1} МБ", n / 1024.0 / 1024.0).replace('.', ",")
    }
}

/// Склонение: plural(5, "строка", "строки", "строк").
pub fn plural<'a>(n: i64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    let n = n.abs();
    if n % 10 == 1 && n % 100 != 11 {
        one
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        few
    } else {
        many
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn shell_quote() {
        assert_eq!(super::shell_quote("/home/a/b.png"), "/home/a/b.png");
        assert_eq!(super::shell_quote("/home/a/my file.png"), "'/home/a/my file.png'");
        assert_eq!(super::shell_quote("/x/it's"), "'/x/it'\\''s'");
    }

    use super::*;

    #[test]
    fn md_plain() {
        let md = "# Заголовок\n\nТекст **жирный** и `код`.\n\n- раз\n- два\n\n1. a\n2. b\n";
        let p = md_to_plain(md);
        assert_eq!(p, "Заголовок\n\nТекст жирный и код.\n\n• раз\n• два\n\n1. a\n2. b");
    }

    #[test]
    fn md_html() {
        assert!(md_to_html("**x**").contains("<strong>x</strong>"));
    }

    #[test]
    fn replace_plain_and_regex() {
        assert!(replacement("(", "", true, false).is_err());
        assert_eq!(replacement(".", "-", false, true).unwrap()("a.b.c"), ("a-b-c".into(), 2));
        assert_eq!(replacement(r"a(\d)", "<$1>", true, false).unwrap()("A1 a2"), ("<1> <2>".into(), 2));
    }

    #[test]
    fn ops() {
        assert_eq!(EditOp::Capitalize.apply("привет мир"), "Привет Мир");
        assert_eq!(EditOp::UniqueLines.apply("a\nb\na"), "a\nb");
        assert_eq!(plural(21, "строка", "строки", "строк"), "строка");
        assert_eq!(plural(12, "строка", "строки", "строк"), "строк");
    }
}
