//! What changed from one version of a project to another.

use crate::{AepInfo, file_name};
use serde::Serialize;

#[derive(Serialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct VersionDiff {
    pub comps_added: Vec<String>,
    pub comps_removed: Vec<String>,
    /// "Main: renamed from “Main Comp”, 1920×1080 → 3840×2160, 30 s → 45 s".
    pub comps_changed: Vec<String>,
    /// File names.
    pub footage_added: Vec<String>,
    pub footage_removed: Vec<String>,
    pub effects_added: Vec<String>,
    pub fonts_added: Vec<String>,
    pub fonts_removed: Vec<String>,
}

fn seconds(s: f64) -> String {
    if (s - s.round()).abs() < 0.005 { format!("{} s", s.round()) } else { format!("{s:.2} s") }
}

/// Compare `old` with `new`. Compositions are matched by their After Effects id, so a renamed comp shows as renamed.
pub fn compare(old: &AepInfo, new: &AepInfo) -> VersionDiff {
    let mut d = VersionDiff::default();
    for c in &new.comps {
        match old.comps.iter().find(|o| o.id == c.id) {
            None => d.comps_added.push(c.name.clone()),
            Some(o) => {
                let mut what = Vec::new();
                if o.name != c.name {
                    what.push(format!("renamed from “{}”", o.name));
                }
                if (o.width, o.height) != (c.width, c.height) {
                    what.push(format!("{}×{} → {}×{}", o.width, o.height, c.width, c.height));
                }
                if (o.frame_rate - c.frame_rate).abs() > 0.001 {
                    what.push(format!(
                        "{} → {} fps",
                        (o.frame_rate * 100.0).round() / 100.0,
                        (c.frame_rate * 100.0).round() / 100.0
                    ));
                }
                if (o.duration - c.duration).abs() > 0.005 {
                    what.push(format!("{} → {}", seconds(o.duration), seconds(c.duration)));
                }
                if !what.is_empty() {
                    d.comps_changed.push(format!("{}: {}", c.name, what.join(", ")));
                }
            }
        }
    }
    d.comps_removed =
        old.comps.iter().filter(|o| !new.comps.iter().any(|c| c.id == o.id)).map(|o| o.name.clone()).collect();
    d.footage_added = new.footage.iter().filter(|f| !old.footage.contains(f)).map(|f| file_name(f)).collect();
    d.footage_removed = old.footage.iter().filter(|f| !new.footage.contains(f)).map(|f| file_name(f)).collect();
    d.effects_added = new.effects.iter().filter(|e| !old.effects.contains(e)).cloned().collect();
    d.fonts_added = new.fonts.iter().filter(|f| !old.fonts.contains(f)).cloned().collect();
    d.fonts_removed = old.fonts.iter().filter(|f| !new.fonts.contains(f)).cloned().collect();
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AepComp, parse, sample::sample};

    #[test]
    fn compare_names_what_changed() {
        let old = parse(&sample("a", "a", None)).unwrap();
        let mut new = old.clone();
        new.comps[0].name = "Main".into();
        new.comps[0].width = 3840;
        new.comps[0].height = 2160;
        new.comps[0].duration = 45.0;
        new.comps.remove(1);
        new.comps.push(AepComp {
            id: 77,
            name: "Outro".into(),
            folder: String::new(),
            width: 1920,
            height: 1080,
            frame_rate: 30.0,
            duration: 5.0,
            layers: 0,
            used_in: 0,
        });
        new.footage.push("/p/02 Assets/new.mov".into());
        new.fonts = vec!["Lato-Bold".into()];
        let d = compare(&old, &new);
        assert_eq!(d.comps_added, ["Outro"]);
        assert_eq!(d.comps_removed, ["Matte"]);
        assert_eq!(d.comps_changed, ["Main: renamed from “Main Comp”, 1920×1080 → 3840×2160, 30 s → 45 s"]);
        assert_eq!(d.footage_added, ["new.mov"]);
        assert_eq!(
            (d.fonts_added.as_slice(), d.fonts_removed.as_slice()),
            (&["Lato-Bold".to_string()][..], &["Inter-Medium".to_string()][..])
        );
        assert_eq!(compare(&old, &old), VersionDiff::default());
    }
}
