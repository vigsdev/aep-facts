//! A project's main format, for a one-line description like "1920×1080 · 30 fps · 155 comps".

use crate::AepInfo;
use serde::Serialize;

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub comps: usize,
    pub width: u32,
    pub height: u32,
    pub frame_rate: f64,
    pub saved_with: Option<String>,
    pub beta: bool,
}

/// The format of the first comp in `main_ids` (comps you consider final renders), else of the longest top-level comps
/// (the most common format if they differ). Precomps are left out: a project's final render is rarely inside another
/// comp. `None` when the project has no comps.
pub fn summary(info: &AepInfo, main_ids: &[u32]) -> Option<ProjectSummary> {
    let main = info.comps.iter().find(|c| main_ids.contains(&c.id));
    let common = || {
        // The main edit is usually the longest top-level comp, while mattes and precomps are short and many. So: the
        // top-level comps as long as the longest one (all comps when none is top-level), and the most common format.
        let top: Vec<&crate::AepComp> = info.comps.iter().filter(|c| c.is_top_level()).collect();
        let pool: Vec<&crate::AepComp> = if top.is_empty() { info.comps.iter().collect() } else { top };
        let longest = pool.iter().map(|c| c.duration).fold(0.0_f64, f64::max);
        let mut counts: Vec<((u32, u32, u64), usize)> = Vec::new();
        for c in pool.iter().filter(|c| c.duration >= longest - 0.01) {
            let key = (c.width, c.height, (c.frame_rate * 1000.0).round() as u64);
            match counts.iter_mut().find(|(k, _)| *k == key) {
                Some((_, n)) => *n += 1,
                None => counts.push((key, 1)),
            }
        }
        // The first format reached wins a tie, so the result doesn't depend on how many there are.
        let best = counts
            .iter()
            .fold(None::<&((u32, u32, u64), usize)>, |b, x| match b {
                Some(b) if b.1 >= x.1 => Some(b),
                _ => Some(x),
            })?
            .0;
        info.comps.iter().find(|c| (c.width, c.height, (c.frame_rate * 1000.0).round() as u64) == best)
    };
    let c = main.or_else(common)?;
    Some(ProjectSummary {
        comps: info.comps.len(),
        width: c.width,
        height: c.height,
        frame_rate: (c.frame_rate * 100.0).round() / 100.0,
        saved_with: info.saved_with.clone(),
        beta: info.beta,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, sample::sample};

    #[test]
    fn summary_prefers_main_comps_then_the_common_format() {
        let info = parse(&sample("a", "a", None)).unwrap();
        let s = summary(&info, &[9]).unwrap();
        assert_eq!((s.width, s.height, s.frame_rate, s.comps), (3840, 2160, 29.97, 2));
        // Without a main comp: the format of the longest comp, not the 4K matte.
        let s = summary(&info, &[]).unwrap();
        assert_eq!((s.width, s.height), (1920, 1080));
    }

    #[test]
    fn many_short_mattes_dont_outvote_the_edit() {
        // Like a real project: one 110 s edit at 1080p and a hundred 4K mattes a few seconds long.
        let mut info = parse(&sample("a", "a", None)).unwrap();
        let comp = |id, name: String, width, height, frame_rate, duration| crate::AepComp {
            id,
            name,
            folder: String::new(),
            width,
            height,
            frame_rate,
            duration,
            layers: 1,
            used_in: 0,
        };
        let edit = comp(2, "00 Main".into(), 1920, 1080, 30.0, 110.0);
        info.comps = (0..100).map(|i| comp(100 + i, format!("matte {i}"), 3840, 2160, 29.97, 3.0)).collect();
        info.comps.push(edit);
        let s = summary(&info, &[]).unwrap();
        assert_eq!((s.width, s.height, s.frame_rate, s.comps), (1920, 1080, 30.0, 101));
    }

    #[test]
    fn a_long_precomp_doesnt_count_as_the_edit() {
        let mut info = parse(&sample("a", "a", None)).unwrap();
        let comp = |id, w, h, duration, used_in| crate::AepComp {
            id,
            name: format!("c{id}"),
            folder: String::new(),
            width: w,
            height: h,
            frame_rate: 25.0,
            duration,
            layers: 1,
            used_in,
        };
        // A 4K background precomp runs longer than the 1080p edit it sits in.
        info.comps = vec![comp(1, 3840, 2160, 120.0, 1), comp(2, 1920, 1080, 90.0, 0)];
        let s = summary(&info, &[]).unwrap();
        assert_eq!((s.width, s.height), (1920, 1080));
    }
}
