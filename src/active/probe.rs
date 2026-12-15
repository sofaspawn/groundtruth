use super::*;
use crate::repo::{Repo, fingerprint};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    Output(String, String),
    Tests(String),
    Path(String),
    Contains(String, String),
    Welcome,
    Unsupported,
}

fn safe(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 160
        && name.split('/').all(|p| {
            !p.is_empty()
                && !p.starts_with('.')
                && !p.starts_with('-')
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

impl Probe {
    pub fn from_text(text: &str) -> Self {
        let text = text.trim_end_matches('.');
        if let Some((path, quoted)) = text
            .strip_prefix("File ")
            .and_then(|s| s.split_once(" contains "))
            && safe(path)
            && let Ok(value) = serde_json::from_str::<String>(quoted)
            && !value.is_empty()
            && value.len() <= 200
            && !value.contains(char::is_control)
        {
            return Self::Contains(path.into(), value);
        }
        if let Some(rest) = text.strip_prefix("python3 ")
            && let Some((path, quoted)) = rest.split_once(" prints ")
            && safe(path)
            && path.ends_with(".py")
            && let Ok(expected) = serde_json::from_str::<String>(quoted)
            && expected.len() <= 256
            && !expected.contains(char::is_control)
        {
            return Self::Output(path.into(), expected);
        }
        if text.eq_ignore_ascii_case("run python tests")
            || text.eq_ignore_ascii_case("run unittest")
        {
            return Self::Tests("test*.py".into());
        }
        if let Some(path) = text.strip_prefix("Run unittest ")
            && safe(path)
            && !path.contains('/')
            && path.ends_with(".py")
        {
            return Self::Tests(path.into());
        }
        if let Some(path) = text
            .strip_prefix("File ")
            .and_then(|s| s.strip_suffix(" exists"))
            && safe(path)
        {
            return Self::Path(path.into());
        }
        Self::Unsupported
    }
    pub fn quoted_path(quote: &str) -> Self {
        let mut paths = quote
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|p| safe(p) && p.contains(['.', '/']));
        match (paths.next(), paths.next()) {
            (Some(path), None) => Self::Path(path.to_owned()),
            _ => Self::Unsupported,
        }
    }
    pub fn select(f: &Finding) -> Self {
        if f.basis.method == "Assisted" {
            let mut proposed = Self::from_text(&f.title);
            if proposed == Self::Unsupported {
                proposed = Self::quoted_path(&f.title)
            }
            return match f.evidence.first().map(|e| e.detail.as_str()) {
                Some("groundtruth verify --demo") => Self::Welcome,
                Some(command) if command == proposed.command() => proposed,
                _ => Self::Unsupported,
            };
        }
        if let Some(Claim::Modified(p) | Claim::Added(p) | Claim::Deleted(p)) = &f.claim
            && safe(p)
        {
            return Self::Path(p.clone());
        }
        if f.category == "Requirements" || f.claim.is_some() {
            Self::from_text(&f.title)
        } else {
            Self::Unsupported
        }
    }
    pub fn command(&self) -> String {
        match self {
            Self::Output(p, _) => format!("python3 -I -B {p}"),
            Self::Tests(p) => format!("python3 -I -B -m unittest discover -s . -p '{p}'"),
            Self::Contains(p, _) => format!("Read source · {p}"),
            Self::Path(p) => format!("Snapshot lookup · {p}"),
            Self::Welcome => "groundtruth verify --demo".into(),
            Self::Unsupported => "No permitted probe".into(),
        }
    }
    fn run(&self, repo: &Repo, cancel: &AtomicBool, f: &mut Finding) -> Result<()> {
        if *self == Self::Welcome {
            *f = welcome(cancel)?;
            return Ok(());
        }
        ensure!(
            *self != Self::Unsupported,
            "No independent oracle for this assertion"
        );
        let snap = repo.snapshot()?;
        f.basis.state = fingerprint(&snap);
        let (verdict, detail) = match self {
            Self::Path(p) => {
                f.basis.kind = "direct observation".into();
                f.title = format!("Observed Git-visible entry · {p}");
                if let Some(entry) = snap.get(p) {
                    (Verdict::Verified, format!("Entry digest {}", entry.digest))
                } else {
                    (Verdict::Unknown, "No entry. Ignored paths excluded.".into())
                }
            }
            #[cfg(target_os = "linux")]
            Self::Contains(p, needle) => {
                f.basis.kind = "static analysis".into();
                f.title = format!("Observed source · {p} contains {needle:?}");
                let state = snap
                    .get(p)
                    .ok_or_else(|| anyhow::anyhow!("Source unavailable"))?;
                let bytes = source::read(&std::fs::File::open(&repo.root)?, p, state)?;
                let text = std::str::from_utf8(&bytes)?;
                match text.lines().position(|line| line.contains(needle)) {
                    Some(n) => (
                        Verdict::Verified,
                        format!("{p}:{} · {}", n + 1, state.digest),
                    ),
                    None => (
                        Verdict::Contradicted,
                        format!("No match in {p} · {}", state.digest),
                    ),
                }
            }
            #[cfg(target_os = "linux")]
            Self::Output(p, e) => {
                f.title = format!("Observed stdout · python3 {p} prints {e:?}");
                python::check(&repo.root, &snap, Some((p, e)), "", cancel)?
            }
            #[cfg(target_os = "linux")]
            Self::Tests(pattern) => {
                f.title = format!("Observed unittest report · {pattern}");
                f.basis.kind = "test report".into();
                python::check(&repo.root, &snap, None, pattern, cancel)?
            }
            _ => anyhow::bail!("No compatible runtime"),
        };
        f.evidence.push(Evidence { path: None, detail });
        ensure!(
            repo.snapshot()? == snap,
            "Stale result · repository changed during verification"
        );
        f.verdict = verdict;
        f.explanation = match self {
            Self::Contains(..) => "Literal UTF-8 match only. Comments can match.",
            Self::Tests(_) => "Only the reported run is established. Test code can fabricate output.",
            Self::Path(_) => "Snapshot membership at check time only.",
            _ => "Exact UTF-8 stdout comparison, allowing one trailing newline. Only the named script was staged.",
        }.into();
        Ok(())
    }
    pub fn execute(&self, repo: &Repo, subject: &str, cancel: &AtomicBool) -> Finding {
        let basis = Basis {
            method: "Active".into(),
            source: subject.into(),
            state: "Unavailable".into(),
            kind: "behavioral test".into(),
        };
        let mut f=Finding{
            basis,title:self.command(),category:"Active".into(),claim:None,verdict:Verdict::Unknown,
            explanation:String::new(),
            evidence:vec![Evidence{path:Some("Action".into()),detail:self.command()}],
            limitation:"Snapshot at check time only. Recheck after edits. No historical or full correctness guarantee.".into()
        };
        if let Err(e) = self.run(repo, cancel, &mut f) {
            f.explanation = format!("Incomplete · {e}")
        }
        f
    }
}
#[test]
fn commands_never_come_from_text() {
    for input in [
        "python3 -c prints \"yes\"",
        "python3 ../app.py prints \"yes\"",
        "Run unittest *",
        "Run unittest -c",
        "Run unittest test.py;rm",
        "Run curl",
    ] {
        assert_eq!(Probe::from_text(input), Probe::Unsupported)
    }
}
