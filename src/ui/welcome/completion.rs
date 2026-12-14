use std::fs;

// Preserve how the user spelled the parent, including ~/ and ../.
fn split(input: &str) -> (&str, &str) {
    if input == "~" {
        return ("~/", "");
    }
    input.split_at(input.rfind('/').map_or(0, |i| i + 1))
}

fn directories(parent: &str) -> Vec<String> {
    let Ok(path) = super::jobs::directory(parent.into()) else {
        return vec![];
    };
    let Ok(entries) = fs::read_dir(path) else {
        return vec![];
    };
    let mut names: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let kind = entry.file_type().ok()?;
            if !(kind.is_dir() || kind.is_symlink() && entry.path().is_dir()) {
                return None;
            }
            let name = entry.file_name().into_string().ok()?;
            (!name.chars().any(char::is_control)).then_some(name)
        })
        .collect();
    names.sort_unstable();
    names
}
