//! Deliberately lexical signals. Never infer breakage from a signature change.
use crate::model::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
pub type Surface = BTreeMap<String, String>;
pub fn relevant(path: &str) -> bool {
    path.ends_with(".rs") || path.ends_with("tsconfig.json")
}
pub fn scan(path: &str, data: &[u8]) -> Option<Surface> {
    let mut out = Surface::new();
    if path.ends_with("tsconfig.json") {
        let doc: serde_json::Value = serde_json::from_slice(data).ok()?;
        for (key, value) in doc["compilerOptions"].as_object()? {
            if matches!(
                key.as_str(),
                "strict" | "noImplicitAny" | "strictNullChecks" | "noUnusedLocals"
            ) && let Some(flag) = value.as_bool()
            {
                out.insert(key.clone(), flag.to_string());
            }
        }
    } else if path.ends_with(".rs") {
        for line in std::str::from_utf8(data).ok()?.lines() {
            let Some(rest) = line.trim().strip_prefix("pub ") else {
                continue;
            };
            let sig = rest.split(['{', ';']).next()?.trim();
            let mut words = sig.trim_start_matches("async ").split_whitespace();
            if !matches!(
                words.next(),
                Some("fn" | "trait" | "type" | "struct" | "enum" | "const")
            ) {
                continue;
            }
            if let Some(name) = words.next().and_then(|s| s.split(['(', '<', ':']).next()) {
                out.insert(name.into(), format!("{:x}", Sha256::digest(sig)));
            }
        }
    } else {
        return None;
    }
    Some(out)
}

pub fn compare(path: &str, before: &FileState, after: Option<&FileState>, out: &mut Vec<Finding>) {
    let Some(old) = &before.surface else { return };
    let empty = Surface::new();
    let new = match after {
        None => &empty,
        Some(file) => match &file.surface {
            Some(s) => s,
            None => return,
        },
    };
    for (name, value) in old {
        if new.get(name) == Some(value) {
            continue;
        }
        let change = if path.ends_with(".rs") {
            if new.contains_key(name) {
                "Public signature changed"
            } else {
                "Public declaration missing"
            }
        } else if value == "true" && new.get(name).is_some_and(|s| s == "false") {
            "Compiler check disabled"
        } else {
            continue;
        };
        out.push(Finding{basis:Default::default(),category:"Risks".into(),claim:None,verdict:Verdict::Unknown,title:format!("{change} · {name}"),explanation:"Review affected callers or compiler coverage.".into(),evidence:vec![Evidence{path:Some(path.into()),detail:format!("{value} → {}",new.get(name).map_or("absent",String::as_str))}],limitation:"Lexical Rust signatures or explicit JSON flags only. Moves, formatting and scopes can affect matches.".into()})
    }
}
