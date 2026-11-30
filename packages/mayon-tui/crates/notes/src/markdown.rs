//! Plain-text markdown preview.
//!
//! The preview is intentionally *not* a markdown renderer: it classifies blocks
//! (heading level, list/task, quote, fenced code, rule) and strips inline syntax
//! so the note reads as plain text with a structural hint. The UI applies the
//! One Dark ink for each block kind; no syntax highlighting is attempted.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// ATX heading with its level (1-6).
    Heading(u8),
    Body,
    Quote,
    List,
    /// `- [ ]` / `- [x]` task item; the payload is the checked flag.
    Task(bool),
    Code,
    Rule,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewLine {
    pub kind: Kind,
    pub text: String,
}

/// Parse `markdown` into preview lines. YAML frontmatter is dropped; a blank
/// source line stays a blank preview line so paragraph spacing is preserved.
pub fn render(markdown: &str) -> Vec<PreviewLine> {
    let lines: Vec<&str> = markdown.lines().collect();
    let start = frontmatter_end(&lines);
    let mut preview = Vec::with_capacity(lines.len().saturating_sub(start));
    let mut in_code = false;
    for raw in &lines[start..] {
        let trimmed = raw.trim();
        if in_code {
            if is_fence(trimmed) {
                in_code = false;
            } else {
                preview.push(PreviewLine {
                    kind: Kind::Code,
                    text: raw.trim_end().to_owned(),
                });
            }
            continue;
        }
        if is_fence(trimmed) {
            in_code = true;
            continue;
        }
        if trimmed.is_empty() {
            preview.push(PreviewLine {
                kind: Kind::Body,
                text: String::new(),
            });
            continue;
        }
        if is_rule(trimmed) {
            preview.push(PreviewLine {
                kind: Kind::Rule,
                text: String::new(),
            });
            continue;
        }
        if let Some((level, text)) = heading(trimmed) {
            preview.push(PreviewLine {
                kind: Kind::Heading(level),
                text: inline(text),
            });
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('>') {
            preview.push(PreviewLine {
                kind: Kind::Quote,
                text: inline(rest.trim_start_matches(['>', ' '])),
            });
            continue;
        }
        if is_table_separator(trimmed) {
            continue;
        }
        if trimmed.starts_with('|') {
            let cells = trimmed
                .trim_matches('|')
                .split('|')
                .map(|cell| inline(cell.trim()))
                .collect::<Vec<_>>();
            preview.push(PreviewLine {
                kind: Kind::Body,
                text: cells.join("  "),
            });
            continue;
        }
        if let Some(text) = list_item(trimmed) {
            let (kind, text) = task_item(text);
            preview.push(PreviewLine {
                kind,
                text: inline(text),
            });
            continue;
        }
        preview.push(PreviewLine {
            kind: Kind::Body,
            text: inline(trimmed),
        });
    }
    // Trailing blank lines add scroll length without content.
    while preview
        .last()
        .is_some_and(|line| line.kind == Kind::Body && line.text.is_empty())
    {
        preview.pop();
    }
    preview
}

/// Index of the first body line, skipping YAML frontmatter. A document that
/// merely starts with a `---` horizontal rule is not mistaken for frontmatter:
/// the candidate block must look like YAML mappings.
fn frontmatter_end(lines: &[&str]) -> usize {
    if lines.first().is_none_or(|line| line.trim() != "---") {
        return 0;
    }
    let Some(end) = lines
        .iter()
        .skip(1)
        .position(|line| line.trim() == "---")
        .map(|offset| offset + 1)
    else {
        return 0;
    };
    if end > 40 {
        return 0;
    }
    let looks_like_yaml = lines[1..end].iter().all(|line| {
        let line = line.trim();
        line.is_empty() || line.contains(':') || line.starts_with('-')
    });
    if looks_like_yaml {
        end + 1
    } else {
        0
    }
}

fn is_fence(line: &str) -> bool {
    line.starts_with("```") || line.starts_with("~~~")
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let level = line
        .chars()
        .take_while(|character| *character == '#')
        .count();
    if level == 0 || level > 6 {
        return None;
    }
    let rest = &line[level..];
    if rest.is_empty() {
        return Some((u8::try_from(level).ok()?, ""));
    }
    rest.strip_prefix(' ')
        .map(|text| (u8::try_from(level).unwrap_or(6), text.trim_end()))
}

fn is_rule(line: &str) -> bool {
    ['-', '*', '_'].iter().any(|marker| {
        let count = line.chars().filter(|character| character == marker).count();
        count >= 3
            && line
                .chars()
                .all(|character| character == *marker || character == ' ')
    })
}

fn is_table_separator(line: &str) -> bool {
    line.contains('-')
        && line
            .chars()
            .all(|character| matches!(character, '|' | '-' | ':' | ' '))
}

fn list_item(line: &str) -> Option<&str> {
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(marker) {
            return Some(rest);
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let rest = &line[digits..];
    rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))
}

fn task_item(text: &str) -> (Kind, &str) {
    if let Some(rest) = text.strip_prefix("[ ] ") {
        (Kind::Task(false), rest)
    } else if let Some(rest) = text
        .strip_prefix("[x] ")
        .or_else(|| text.strip_prefix("[X] "))
    {
        (Kind::Task(true), rest)
    } else {
        (Kind::List, text)
    }
}

/// Strip inline markdown syntax so the preview stays plain text: images and
/// links keep their label, wikilinks keep the alias/target, emphasis/code
/// markers disappear, HTML comments are dropped.
pub fn inline(text: &str) -> String {
    let text = strip_comments(text);
    let text = strip_links(&text);
    let text = strip_wikilinks(&text);
    let text = text.replace("**", "").replace("__", "");
    let text = text.replace('`', "");
    let text = strip_emphasis(&text, '*');
    strip_emphasis(&text, '_')
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        match rest[start + 4..].find("-->") {
            Some(end) => rest = &rest[start + 4 + end + 3..],
            None => rest = "",
        }
    }
    out.push_str(rest);
    out
}

/// Strip `[label](url)` links and `![alt](url)` images. A link keeps its label
/// (or the URL when the label is empty); an image keeps its alt text. Anything
/// without a closed target is left as written.
fn strip_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        let image = character == '!' && characters.peek() == Some(&'[');
        if character != '[' && !image {
            out.push(character);
            continue;
        }
        if image {
            let _ = characters.next();
        }
        let mut label = String::new();
        let mut closed = false;
        for next in characters.by_ref() {
            if next == ']' {
                closed = true;
                break;
            }
            label.push(next);
        }
        let mut url = String::new();
        if closed && characters.peek() == Some(&'(') {
            let _ = characters.next();
            let mut depth = 0u32;
            let mut closed_url = false;
            for next in characters.by_ref() {
                match next {
                    '(' => {
                        depth += 1;
                        url.push(next);
                    }
                    ')' if depth == 0 => {
                        closed_url = true;
                        break;
                    }
                    ')' => {
                        depth = depth.saturating_sub(1);
                        url.push(next);
                    }
                    other => url.push(other),
                }
            }
            if closed_url {
                if label.is_empty() || image {
                    let visible = if image && !label.is_empty() {
                        label
                    } else {
                        url.trim().to_owned()
                    };
                    out.push_str(&visible);
                } else {
                    out.push_str(&label);
                }
                continue;
            }
        }
        if image {
            out.push('!');
        }
        out.push('[');
        out.push_str(&label);
        if closed {
            out.push(']');
        }
        if !url.is_empty() {
            out.push('(');
            out.push_str(&url);
            out.push(')');
        }
    }
    out
}

/// `[[target]]` keeps the target; `[[target|alias]]` keeps the alias and
/// `[[target#heading]]` keeps the target. Embedded `![[...]]` loses the `!`.
fn strip_wikilinks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("[[") {
        let prefix_end = if rest[..start].ends_with('!') {
            start - 1
        } else {
            start
        };
        out.push_str(&rest[..prefix_end]);
        let after = &rest[start + 2..];
        match after.find("]]") {
            Some(end) => {
                let inner = &after[..end];
                let alias = inner.split_once('|').map(|(_, alias)| alias.trim());
                let target = alias
                    .filter(|alias| !alias.is_empty())
                    .unwrap_or_else(|| inner.split('#').next().unwrap_or("").trim());
                out.push_str(target);
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Remove pairs of single emphasis markers. Underscores only count as emphasis
/// when they sit on word boundaries, so `snake_case` survives.
fn strip_emphasis(text: &str, marker: char) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < characters.len() {
        if characters[index] != marker {
            out.push(characters[index]);
            index += 1;
            continue;
        }
        let opens =
            marker != '_' || index == 0 || !characters[index.saturating_sub(1)].is_alphanumeric();
        let close = (index + 1..characters.len()).find(|&candidate| {
            characters[candidate] == marker
                && (marker != '_'
                    || candidate + 1 == characters.len()
                    || !characters[candidate + 1].is_alphanumeric())
        });
        match close.filter(|close| opens && *close > index + 1) {
            Some(close) => {
                for character in &characters[index + 1..close] {
                    out.push(*character);
                }
                index = close + 1;
            }
            None => {
                out.push(marker);
                index += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(lines: &[PreviewLine]) -> Vec<Kind> {
        lines.iter().map(|line| line.kind).collect()
    }

    #[test]
    fn headings_keep_their_level_and_strip_inline_markup() {
        let lines = render("# 一级 **标题**\n## 二级 `代码`\n###### 六级\n#无空格不是标题");
        assert_eq!(
            kinds(&lines),
            vec![
                Kind::Heading(1),
                Kind::Heading(2),
                Kind::Heading(6),
                Kind::Body
            ]
        );
        assert_eq!(lines[0].text, "一级 标题");
        assert_eq!(lines[1].text, "二级 代码");
        assert_eq!(lines[3].text, "#无空格不是标题");
    }

    #[test]
    fn lists_tasks_quotes_rules_and_code_are_classified() {
        let lines = render(
            "- 普通项\n- [ ] 待办\n- [x] 完成\n1. 有序\n> 引用 **粗体**\n---\n```rust\nlet x = 1;\n```",
        );
        assert_eq!(
            kinds(&lines),
            vec![
                Kind::List,
                Kind::Task(false),
                Kind::Task(true),
                Kind::List,
                Kind::Quote,
                Kind::Rule,
                Kind::Code,
            ]
        );
        assert_eq!(lines[0].text, "普通项");
        assert_eq!(lines[1].text, "待办");
        assert_eq!(lines[2].text, "完成");
        assert_eq!(lines[3].text, "有序");
        assert_eq!(lines[4].text, "引用 粗体");
        assert_eq!(lines[6].text, "let x = 1;");
    }

    #[test]
    fn code_fences_keep_content_verbatim_and_ignore_inline_markers() {
        let lines = render("```\n[ ] **not a task**\n# not a heading\n```\n正文");
        assert_eq!(kinds(&lines), vec![Kind::Code, Kind::Code, Kind::Body]);
        assert_eq!(lines[0].text, "[ ] **not a task**");
        assert_eq!(lines[1].text, "# not a heading");
        assert_eq!(lines[2].text, "正文");
    }

    #[test]
    fn links_images_and_wikilinks_become_plain_text() {
        assert_eq!(
            inline("看 [文档](https://example.com/a) 和 ![图](x.png)"),
            "看 文档 和 图"
        );
        assert_eq!(
            inline("[[笔记]] / [[笔记|别名]] / [[子目录/笔记#小节]]"),
            "笔记 / 别名 / 子目录/笔记"
        );
        assert_eq!(inline("![[嵌入]]"), "嵌入");
        assert_eq!(inline("[无标签]()"), "无标签");
        assert_eq!(inline("未闭合 [链接] 保持"), "未闭合 [链接] 保持");
    }

    #[test]
    fn emphasis_is_stripped_but_identifiers_survive() {
        assert_eq!(
            inline("*斜体* 与 **粗体** 与 _强调_"),
            "斜体 与 粗体 与 强调"
        );
        assert_eq!(inline("snake_case_name"), "snake_case_name");
        assert_eq!(inline("2 * 3 * 4"), "2  3  4");
        assert_eq!(inline("`code`"), "code");
        assert_eq!(inline("<!-- 注释 -->可见"), "可见");
    }

    #[test]
    fn yaml_frontmatter_is_dropped_but_a_leading_rule_is_not() {
        let with_frontmatter = render("---\ntitle: 笔记\ntags: [a, b]\n---\n正文");
        assert_eq!(kinds(&with_frontmatter), vec![Kind::Body]);
        assert_eq!(with_frontmatter[0].text, "正文");

        let leading_rule = render("---\n# 标题\n---\n正文");
        assert_eq!(
            kinds(&leading_rule),
            vec![Kind::Rule, Kind::Heading(1), Kind::Rule, Kind::Body]
        );
    }

    #[test]
    fn tables_keep_rows_without_the_separator_row() {
        let lines = render("| 名称 | 值 |\n| --- | --- |\n| a | 1 |");
        assert_eq!(kinds(&lines), vec![Kind::Body, Kind::Body]);
        assert_eq!(lines[0].text, "名称  值");
        assert_eq!(lines[1].text, "a  1");
    }

    #[test]
    fn blank_lines_are_preserved_inside_and_trimmed_at_the_end() {
        let lines = render("# 标题\n\n第一段\n\n");
        assert_eq!(
            kinds(&lines),
            vec![Kind::Heading(1), Kind::Body, Kind::Body]
        );
        assert_eq!(lines[1].text, "");
        // Only the blank separator between blocks remains.
        assert_eq!(lines.len(), 3);
        assert!(render("").is_empty());
        assert!(render("\n\n").is_empty());
    }
}
