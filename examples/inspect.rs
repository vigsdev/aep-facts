//! What an `.aep` holds:
//!
//!     cargo run --example inspect -- project.aep            # a readable summary
//!     cargo run --example inspect -- --json project.aep     # everything, as JSON
//!     cargo run --example inspect -- v1.aep v2.aep          # what changed from v1 to v2 (JSON)
//!
//! The files are only read.

use aep_facts::{AepInfo, FootageKind};
use std::process::ExitCode;

/// Comma-separated, with "…" after `max` items.
fn some(items: &[String], max: usize) -> String {
    let shown = items.iter().take(max).cloned().collect::<Vec<_>>().join(", ");
    if items.len() > max { format!("{shown}…") } else { shown }
}

/// Effects that need a plugin: not After Effects' own, not Cycore's (which ships with it), and not presets saved
/// inside the project ("Pseudo/…", like Animation Composer's controls).
fn third_party(effects: &[String]) -> Vec<String> {
    effects
        .iter()
        .filter(|e| {
            !e.starts_with("ADBE ") && !e.starts_with("CC ") && !e.starts_with("CS ") && !e.starts_with("Pseudo/")
        })
        .cloned()
        .collect()
}

fn readable(path: &str, info: &AepInfo) {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    println!("{name}");
    let when = info.saved_at.as_deref().map(|t| t.get(..16).unwrap_or(t).replace('T', " ")).unwrap_or_default();
    let version = match (&info.saved_with, info.build) {
        (Some(v), Some(b)) => format!("After Effects {v} (build {b})"),
        _ => "unknown".into(),
    };
    let extra = [info.beta.then(|| "Beta".to_string()), info.platform.clone()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ");
    println!(
        "Saved with    {version}{}{}",
        if extra.is_empty() { String::new() } else { format!(" {extra}") },
        if when.is_empty() { String::new() } else { format!(", {when}") }
    );
    if let Some(s) = aep_facts::summary(info, &[]) {
        println!("Main format   {}×{} · {} fps · {} comps", s.width, s.height, s.frame_rate, s.comps);
    }
    let mut finals: Vec<_> = info.comps.iter().filter(|c| c.is_top_level()).collect();
    finals.sort_by(|a, b| b.duration.total_cmp(&a.duration));
    let finals: Vec<String> = finals.iter().map(|c| format!("{} ({:.0} s)", c.name, c.duration)).collect();
    if !finals.is_empty() {
        println!("Final renders {}", some(&finals, 3));
    }
    let files = info.footage_items.iter().filter(|f| f.kind == FootageKind::File).count();
    let solids = info.footage_items.iter().filter(|f| f.kind == FootageKind::Solid).count();
    let unused = info.footage_items.iter().filter(|f| f.kind == FootageKind::File && f.used_in == 0).count();
    println!("Footage       {files} files, {solids} solids · {unused} imported but unused");
    if !info.fonts.is_empty() {
        println!("Fonts         {}", some(&info.fonts, 4));
    }
    let plugins = third_party(&info.effects);
    println!(
        "Effects       {}{}",
        info.effects.len(),
        if plugins.is_empty() { ", all built in".to_string() } else { format!(", plugins: {}", some(&plugins, 3)) }
    );
    for q in &info.render_queue {
        let output = match (&q.output_file, &q.output_template) {
            (Some(f), Some(t)) => format!(" → {f} ({t})"),
            (Some(f), None) => format!(" → {f}"),
            _ => String::new(),
        };
        println!("Render Queue  {}{output}", q.comp_name.as_deref().unwrap_or("?"));
    }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
    args.retain(|a| a != "--json");
    let read = |p: &str| match aep_facts::read_file(p) {
        Ok(info) => Some(info),
        Err(e) => {
            eprintln!("{p}: {e}");
            None
        }
    };
    match args.as_slice() {
        [one] => {
            let Some(info) = read(one) else { return ExitCode::FAILURE };
            if json {
                let out = serde_json::json!({ "file": one, "summary": aep_facts::summary(&info, &[]), "info": info });
                println!("{}", serde_json::to_string_pretty(&out).unwrap());
            } else {
                readable(one, &info);
            }
        }
        [old, new] => {
            let (Some(a), Some(b)) = (read(old), read(new)) else { return ExitCode::FAILURE };
            let out = serde_json::json!({
                "from": old,
                "to": new,
                "sameProject": aep_facts::lineage::same_family(&a, &b),
                "savedFromFirst": aep_facts::lineage::saved_from(&b, &[&a]).is_some(),
                "changes": aep_facts::compare(&a, &b),
            });
            println!("{}", serde_json::to_string_pretty(&out).unwrap());
        }
        _ => {
            eprintln!("Usage: inspect [--json] <file.aep> [newer.aep]");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
