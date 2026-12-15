//! Preserve source line numbers, excluding Markdown blocks that are not assertions.
use pulldown_cmark::{Event, Options, Parser, Tag};

pub fn lines(input: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut blocked = vec![false; input.lines().count()];
    let mut offsets = vec![0];
    offsets.extend(input.match_indices('\n').map(|(i, _)| i + 1));
    let mut incidental = false;
    for (event, range) in Parser::new_ext(input, Options::ENABLE_TABLES).into_offset_iter() {
        let Event::Start(tag) = event else { continue };
        let raw = &input[range.clone()];
        let skip = match tag {
            Tag::Heading { .. } => {
                let title = raw
                    .trim_matches(|c: char| c == '#' || c.is_whitespace() || c == '*')
                    .to_lowercase();
                incidental = [
                    "commit",
                    "commit history",
                    "keyboard",
                    "key bindings",
                    "keybindings",
                    "controls",
                    "shortcuts",
                    "usage",
                    "instructions",
                    "how to",
                    "example",
                    "next steps",
                    "changelog",
                ]
                .iter()
                .any(|s| title.starts_with(s));
                true
            }
            Tag::CodeBlock(_) | Tag::BlockQuote(_) | Tag::HtmlBlock | Tag::TableHead => true,
            Tag::Table(_) => {
                let header = raw.lines().next().unwrap_or("").to_lowercase();
                let cols = header
                    .trim()
                    .trim_matches('|')
                    .split('|')
                    .map(|s| s.trim().trim_matches('*'))
                    .collect::<Vec<_>>();
                !matches!(
                    cols.as_slice(),
                    [
                        "check"
                            | "test"
                            | "suite"
                            | "verification"
                            | "requirement"
                            | "task"
                            | "feature"
                            | "claim",
                        "result" | "status" | "outcome" | "verdict"
                    ]
                ) || incidental
            }
            _ => incidental,
        };
        if skip {
            let start = offsets
                .partition_point(|&x| x <= range.start)
                .saturating_sub(1);
            let end = offsets
                .partition_point(|&x| x < range.end)
                .min(blocked.len());
            blocked[start.min(end)..end].fill(true)
        }
    }
    input
        .lines()
        .enumerate()
        .zip(blocked)
        .filter_map(|((n, s), skip)| {
            let s = s.trim();
            (!skip && !s.is_empty()).then_some((n, s))
        })
}

pub fn clauses(input: &str) -> impl Iterator<Item = (usize, String)> + '_ {
    lines(input).flat_map(|(n, raw)| {
        let mut parts = Vec::new();
        let raw = raw.trim();
        if raw.contains('|') || raw.contains("](") || raw.contains(" prints \"") {
            return vec![(n, raw.to_owned())];
        }
        let s = raw.trim_start_matches(
            ["- ", "* ", "+ "]
                .iter()
                .find(|s| raw.starts_with(**s))
                .copied()
                .unwrap_or("\0"),
        );
        let s = s
            .split_once(". ")
            .filter(|(num, _)| num.parse::<u32>().is_ok())
            .map_or(s, |(_, tail)| tail);
        let s = s
            .replace("**", "")
            .replace(", and ", " and ")
            .replace("; ", ". ");
        for sentence in s.split(". ") {
            let sentence = sentence.trim().trim_end_matches('.');
            let lower = sentence.to_lowercase();
            if [
                "run ", "press ", "use ", "try ", "to ", "you ", "if ", "i will ", "i’ll ",
                "i plan ", "example", "git ",
            ]
            .iter()
            .any(|p| lower.starts_with(p))
                || sentence.ends_with('?')
            {
                continue;
            }
            if lower.contains(" not ") || lower.contains("n't ") || lower.starts_with("no ") {
                parts.push((n, sentence.to_owned()));
                continue;
            }
            let mut clause = String::new();
            for piece in sentence.split(" and ") {
                let piece = piece
                    .trim()
                    .trim_start_matches("I ")
                    .trim_start_matches("I've ");
                if piece.is_empty() {
                    continue;
                }
                if clause.is_empty() {
                    clause = piece.into();
                    continue;
                }
                let start = piece.to_ascii_lowercase();
                let verb = clause.split_whitespace().next().unwrap_or("");
                let another_path = matches!(
                    verb.to_ascii_lowercase().as_str(),
                    "modified" | "edited" | "updated" | "added" | "created" | "removed" | "deleted"
                ) && !piece.contains(' ')
                    && piece.contains(['.', '/']);
                if another_path {
                    let next = format!("{verb} {piece}");
                    parts.push((n, std::mem::replace(&mut clause, next)));
                } else if [
                    "modified ",
                    "updated ",
                    "edited ",
                    "created ",
                    "added ",
                    "removed ",
                    "deleted ",
                    "implemented ",
                    "published ",
                    "deployed ",
                    "tests ",
                    "all tests ",
                    "cargo test ",
                    "no dependency ",
                    "dependencies ",
                ]
                .iter()
                .any(|p| start.starts_with(p))
                    || crate::claims::count_claim(&start).is_some()
                {
                    parts.push((n, std::mem::replace(&mut clause, piece.into())));
                } else {
                    clause.push_str(" and ");
                    clause.push_str(piece);
                }
            }
            if !clause.is_empty() {
                parts.push((n, clause))
            }
        }
        parts
    })
}
