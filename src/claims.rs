use crate::model::Claim;

// Match whole statements only. A substring inside a negation is not a claim.
pub fn extract(summary: &str) -> Vec<Claim> {
    let mut claims = Vec::new();
    for (_, line) in crate::markdown::clauses(summary) {
        let line = line
            .trim()
            .trim_start_matches("- ")
            .trim_end_matches('.')
            .trim();
        let lower = line.to_ascii_lowercase();
        let claim = match lower.as_str() {
            "tests passed" | "tests pass" | "cargo test passed" => Claim::TestsPassed,
            "all tests pass" | "all tests passed" => Claim::AllTestsPassed,
            "dependencies changed" | "changed dependencies" => Claim::DependenciesChanged(true),
            "no dependency changes" | "dependencies unchanged" => Claim::DependenciesChanged(false),

            _ => {
                if let Some(n) = count_claim(&lower) {
                    let claim = Claim::PassCount(n);
                    if !claims.contains(&claim) {
                        claims.push(claim)
                    }
                    continue;
                }
                let Some((verb, path)) = line.split_once(' ') else {
                    continue;
                };
                let path = path.trim_matches('`').trim_start_matches("./");
                if path.is_empty()
                    || path.contains(char::is_whitespace)
                    || path.starts_with('/')
                    || path.split('/').any(|p| p == "..")
                {
                    continue;
                }
                match verb.to_ascii_lowercase().as_str() {
                    "modified" | "edited" | "updated" => Claim::Modified(path.into()),
                    "added" | "created" if path.contains(['.', '/']) => Claim::Added(path.into()),
                    "deleted" | "removed" if path.contains(['.', '/']) => {
                        Claim::Deleted(path.into())
                    }
                    _ => continue,
                }
            }
        };
        if !claims.contains(&claim) {
            claims.push(claim)
        }
    }
    claims
}

pub fn count_claim(text: &str) -> Option<usize> {
    let mut words = text.split_whitespace();
    let n = words.next()?.parse().ok()?;
    match (words.next()?, words.next(), words.next()) {
        ("passed", None, None) | ("tests", Some("passed"), None) => Some(n),
        _ => None,
    }
}

#[test]
fn ignore_examples_and_decompose_operations() {
    let reply = "## Changes\n- I updated `src/lib.rs` and `a.rs` and tests passed.\nEdited a.rs\n> Modified fake.rs\n~~~\nModified fake.rs\n~~~\n## Commits\n- Added fake.rs";
    assert_eq!(
        extract(reply),
        [
            Claim::Modified("src/lib.rs".into()),
            Claim::Modified("a.rs".into()),
            Claim::TestsPassed
        ]
    );
}
