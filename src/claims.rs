use crate::model::Claim;

// Match whole statements only. A substring inside a negation is not a claim.
pub fn extract(summary: &str) -> Vec<Claim> {
    let mut claims = Vec::new();
    for line in summary.lines() {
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
            s if count_claim(s).is_some() => Claim::PassCount(count_claim(s).unwrap()),
            _ => {
                let Some((verb, path)) = line.split_once(' ') else {
                    continue;
                };
                if !matches!(
                    verb.to_ascii_lowercase().as_str(),
                    "modified" | "updated" | "edited"
                ) {
                    continue;
                }
                let path = path.trim_matches('`').trim_start_matches("./");
                if path.is_empty()
                    || path.contains(char::is_whitespace)
                    || path.starts_with('/')
                    || path.split('/').any(|p| p == "..")
                {
                    continue;
                }
                Claim::Modified(path.into())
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
