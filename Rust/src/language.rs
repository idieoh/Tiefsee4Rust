//! Bundled native labels. The first column preserves Tiefsee's Traditional Chinese wording.
use std::{cell::Cell, collections::HashMap, sync::OnceLock};
pub const NAMES: [&str; 5] = ["繁體中文", "English", "简体中文", "日本語", "Русский"];
thread_local! {static LANGUAGE:Cell<usize>=const {Cell::new(0)};}
static ROWS: OnceLock<HashMap<&'static str, [&'static str; 4]>> = OnceLock::new();
fn labels() -> &'static HashMap<&'static str, [&'static str; 4]> {
    ROWS.get_or_init(|| {
        include_str!("labels.tsv")
            .lines()
            .map(|line| {
                let (key, row) = line.split_once('\t').expect("label key");
                let fields = row
                    .split('\t')
                    .collect::<Vec<_>>()
                    .try_into()
                    .expect("four translations");
                (key, fields)
            })
            .collect()
    })
}
pub fn set(language: usize) {
    LANGUAGE.set(if language < NAMES.len() { language } else { 0 })
}
pub fn index() -> usize {
    LANGUAGE.get()
}
pub fn tr(key: &str) -> &str {
    match index() {
        0 => key,
        i => labels().get(key).map_or(key, |values| values[i - 1]),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_language_has_every_label() {
        assert!(labels().len() >= 140);
        assert_eq!(labels().len(), include_str!("labels.tsv").lines().count());
        for i in 1..NAMES.len() {
            set(i);
            for k in labels().keys() {
                assert!(!tr(k).is_empty());
            }
        }
        set(1);
        assert_eq!(tr("開啟檔案"), "Open file");
        set(0);
        assert_eq!(tr("開啟檔案"), "開啟檔案");
    }
}
