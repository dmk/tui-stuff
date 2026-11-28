use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
};
use std::sync::LazyLock;
use two_face::{
    re_exports::syntect::{
        easy::HighlightLines,
        highlighting::{FontStyle, Theme},
        parsing::SyntaxSet,
        util::LinesWithEndings,
    },
    theme::EmbeddedThemeName,
};

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);
static THEME: LazyLock<Theme> =
    LazyLock::new(|| two_face::theme::extra()[EmbeddedThemeName::CatppuccinMocha].clone());

pub fn highlight(code: &str, language: Option<&str>) -> Text<'static> {
    let code = code.replace('\t', "    ");
    let syntax = language
        .map(str::trim)
        .filter(|language| !language.is_empty())
        .and_then(|language| SYNTAXES.find_syntax_by_token(language));
    let Some(syntax) = syntax else {
        return Text::from(code);
    };

    let mut highlighter = HighlightLines::new(syntax, &THEME);
    let mut lines = Vec::new();
    for line in LinesWithEndings::from(&code) {
        let Ok(tokens) = highlighter.highlight_line(line, &SYNTAXES) else {
            return Text::from(code);
        };
        lines.push(Line::from_iter(tokens.into_iter().filter_map(
            |(style, token)| {
                let token = token.trim_end_matches(['\r', '\n']);
                if token.is_empty() {
                    return None;
                }
                let color = style.foreground;
                let mut modifiers = Modifier::empty();
                modifiers.set(Modifier::BOLD, style.font_style.contains(FontStyle::BOLD));
                modifiers.set(
                    Modifier::ITALIC,
                    style.font_style.contains(FontStyle::ITALIC),
                );
                modifiers.set(
                    Modifier::UNDERLINED,
                    style.font_style.contains(FontStyle::UNDERLINE),
                );
                Some(Span::styled(
                    token.to_owned(),
                    Style::new()
                        .fg(Color::Rgb(color.r, color.g, color.b))
                        .add_modifier(modifiers),
                ))
            },
        )));
    }
    Text::from(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_dockerfile_instructions_and_shell_variables() {
        for (code, language) in [
            ("FROM alpine:3\nCMD [\"echo\", \"hello\"]", "Dockerfile"),
            ("docker run -v \"$PWD:/work:ro\" alpine", "bash"),
        ] {
            let text = highlight(code, Some(language));
            let colors: Vec<_> = text
                .iter()
                .flatten()
                .filter_map(|span| span.style.fg)
                .collect();
            assert!(colors.iter().any(|color| color != &colors[0]), "{language}");
            assert_eq!(text.to_string(), code);
        }
    }

    #[test]
    fn unknown_or_omitted_language_preserves_plain_code_and_indent() {
        for language in [Some("not-a-language"), None] {
            let text = highlight("\tprint(1)\n\n  print(2)", language);
            assert_eq!(text.to_string(), "    print(1)\n\n  print(2)");
            assert!(text.iter().flatten().all(|span| span.style.fg.is_none()));
        }
    }
}
