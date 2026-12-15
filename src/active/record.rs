//! Active results are dated observations. They never replace frozen turn verdicts.
use super::*;
use crate::{history::Receipt, repo::Repo};
use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn identity(r: &Receipt) -> String {
    let data =
        serde_json::to_vec(&(r.provider, &r.session, &r.turn, &r.at, &r.prompt, &r.reply)).unwrap();
    format!("{:x}", Sha256::digest(data))
}

pub fn record(
    repo: &Repo,
    key: &str,
    subject: &str,
    probe: &Probe,
    cancel: &AtomicBool,
) -> Result<Finding> {
    let dir = repo.data.join("active").join(key);
    fs::create_dir_all(&dir)?;
    let start = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let mut log = tempfile::Builder::new()
        .prefix("attempt-")
        .tempfile_in(&dir)?;
    serde_json::to_writer(&mut log, &(start, subject, probe.command()))?;
    let (_, path) = log.keep()?;
    let mut f = probe.execute(repo, subject, cancel);
    f.basis.source = format!("{subject} · {start} ms UTC · {}", f.basis.source);
    let file = tempfile::NamedTempFile::new_in(&dir)?;
    serde_json::to_writer(&file, &f)?;
    file.persist(path.with_extension("result"))?;
    Ok(f)
}

pub fn save_reviews(repo: &Repo, key: &str, reviews: &[Finding]) -> Result<()> {
    let dir = repo.data.join("active").join(key);
    fs::create_dir_all(&dir)?;
    for f in reviews {
        let file = tempfile::NamedTempFile::new_in(&dir)?;
        serde_json::to_writer(&file, f)?;
        let name = format!("{:x}.result", Sha256::digest(f.title.as_bytes()));
        file.persist(dir.join(name))?;
    }
    Ok(())
}

pub fn load(repo: &Repo, r: &mut Receipt) {
    let dir = repo.data.join("active").join(identity(r));
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<_> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|s| s == "result"))
        .collect();
    paths.sort_by_key(|p| std::cmp::Reverse(p.metadata().ok().and_then(|m| m.modified().ok())));
    for path in paths.iter().take(32) {
        if let Ok(file) = fs::File::open(path)
            && let Ok(f) = serde_json::from_reader::<_, Finding>(file)
            && (f.basis.method == "Active"
                || (f.basis.method == "Assisted" && f.verdict == Verdict::Unknown))
            && f.category == "Active"
            && f.claim.is_none()
        {
            r.findings.push(f)
        }
    }
}
pub fn targets(r: &Receipt) -> impl Iterator<Item = (&Finding, Probe)> {
    r.findings
        .iter()
        .filter(|f| {
            f.verdict != Verdict::Verified && (f.claim.is_some() || f.category == "Requirements")
        })
        .filter_map(|f| {
            let p = Probe::select(f);
            (p != Probe::Unsupported).then_some((f, p))
        })
}
