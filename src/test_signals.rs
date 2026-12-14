//! Small, source-free summaries for comparing test files across snapshots.
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Signals {
    pub tests: Vec<usize>,
    pub assertions: Vec<usize>,
    pub comparisons: Vec<usize>,
    pub skips: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unconditional: Vec<usize>,
}

pub fn is_test(path: &str) -> bool {
    let file = path.rsplit('/').next().unwrap_or(path);
    let Some((stem, ext)) = file.rsplit_once('.') else {
        return false;
    };
    matches!(
        ext,
        "rs" | "py" | "js" | "jsx" | "ts" | "tsx" | "go" | "c" | "cpp" | "java"
    ) && (path
        .split('/')
        .any(|s| matches!(s, "tests" | "test" | "__tests__" | "spec"))
        || stem.starts_with("test_")
        || stem.ends_with("_test")
        || stem.ends_with(".test")
        || stem.ends_with(".spec")
        || stem.ends_with("Test")
        || stem == "tests")
}

pub fn scan(bytes: &[u8]) -> Option<Signals> {
    let mut result = Signals::default();
    for (i, line) in std::str::from_utf8(bytes).ok()?.lines().enumerate() {
        let line = line.trim_start();
        let starts = |choices: &[&str]| choices.iter().any(|prefix| line.starts_with(prefix));
        if starts(&[
            "def test_",
            "async def test_",
            "#[test]",
            "#[tokio::test]",
            "it(",
            "test(",
            "func Test",
            "@Test",
        ]) {
            result.tests.push(i + 1)
        }
        if starts(&[
            "assert ",
            "assert(",
            "assert!",
            "assert_eq!",
            "assert_ne!",
            "self.assert",
            "expect(",
            "assert.",
            "assertEquals",
            "require.",
        ]) {
            result.assertions.push(i + 1);
            if matches!(
                line.trim_end_matches(';').trim(),
                "assert True"
                    | "assert 1"
                    | "assert!(true)"
                    | "assert(true)"
                    | "self.assertTrue(True)"
                    | "expect(true).toBe(true)"
            ) {
                result.unconditional.push(i + 1);
            }
            if [
                "==",
                "!=",
                "assert_eq",
                "assert_ne",
                "Equal",
                ".toBe(",
                ".toEqual(",
            ]
            .iter()
            .any(|s| line.contains(s))
            {
                result.comparisons.push(i + 1)
            }
        }
        if starts(&[
            "#[ignore",
            "@pytest.mark.skip",
            "pytest.skip(",
            "@unittest.skip",
            "test.skip(",
            "it.skip(",
            "t.Skip(",
            "@Disabled",
        ]) {
            result.skips.push(i + 1)
        }
    }
    Some(result)
}
