//! File search: instant filename filtering, recursive search and filters
//! (extension, size, modified date).
//!
//! Queries are plain text split into whitespace-separated terms that must
//! all appear in the filename (case-insensitive), plus structured filters:
//!
//! - `ext:pdf` — extension match (dot optional)
//! - `size:>10mb`, `size:<200kb` — byte size with `b/kb/mb/gb` units
//! - `after:2026-01-01`, `before:2026-06-30` — modification date (UTC midnight)
//!
//! Unknown `key:value` tokens fall back to plain terms, so searching for a
//! file literally named `foo:bar` still works. Results are ranked
//! (exact → prefix → substring) and capped at [`MAX_RESULTS`]; the total
//! match count is reported separately so the UI can show "500+".

use crate::indexing::{FileIndex, IndexEntry};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Maximum results returned to the UI (totals may exceed this).
pub const MAX_RESULTS: usize = 500;

/// A parsed search query. `Default` is the empty query (matches
/// everything) with hidden files included.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    /// Lowercased substrings that must all appear in the filename.
    pub terms: Vec<String>,
    /// Lowercased extension without the dot.
    pub ext: Option<String>,
    pub size_min: Option<u64>,
    pub size_max: Option<u64>,
    pub after: Option<SystemTime>,
    pub before: Option<SystemTime>,
    /// Dotfiles match only when true (mirrors the Show hidden setting).
    pub include_hidden: bool,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            terms: Vec::new(),
            ext: None,
            size_min: None,
            size_max: None,
            after: None,
            before: None,
            include_hidden: true,
        }
    }
}

impl Query {
    pub fn parse(input: &str) -> Self {
        let mut q = Query::default();
        for token in input.split_whitespace() {
            let lower = token.to_lowercase();
            if let Some(rest) = lower.strip_prefix("ext:") {
                let ext = rest.trim_start_matches('.').to_string();
                if !ext.is_empty() {
                    q.ext = Some(ext);
                    continue;
                }
            } else if let Some(rest) = lower.strip_prefix("size:") {
                if let Some((op, bytes)) = parse_size_filter(rest) {
                    match op {
                        '>' => q.size_min = Some(bytes.saturating_add(1)),
                        '<' => q.size_max = Some(bytes.saturating_sub(1)),
                        _ => {
                            q.size_min = Some(bytes);
                            q.size_max = Some(bytes);
                        }
                    }
                    continue;
                }
            } else if let Some(rest) = lower.strip_prefix("after:") {
                if let Some(t) = parse_date(rest) {
                    q.after = Some(t);
                    continue;
                }
            } else if let Some(rest) = lower.strip_prefix("before:") {
                if let Some(t) = parse_date(rest) {
                    q.before = Some(t);
                    continue;
                }
            }
            // Plain term (or an unrecognized filter — keep it searchable).
            if !lower.is_empty() {
                q.terms.push(lower);
            }
        }
        q
    }

    /// True when the query carries no terms and no filters.
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
            && self.ext.is_none()
            && self.size_min.is_none()
            && self.size_max.is_none()
            && self.after.is_none()
            && self.before.is_none()
    }

    /// Does this entry satisfy every term and filter?
    pub fn matches(&self, entry: &IndexEntry) -> bool {
        if !self.include_hidden && entry.name_lower.starts_with('.') {
            return false;
        }
        for term in &self.terms {
            if !entry.name_lower.contains(term.as_str()) {
                return false;
            }
        }
        if let Some(ext) = &self.ext {
            let got = std::path::Path::new(&entry.meta.name)
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if &got != ext {
                return false;
            }
        }
        if let Some(min) = self.size_min {
            if entry.meta.is_dir || entry.meta.size < min {
                return false;
            }
        }
        if let Some(max) = self.size_max {
            if entry.meta.is_dir || entry.meta.size > max {
                return false;
            }
        }
        if let Some(after) = self.after {
            match entry.meta.modified {
                Some(m) if m >= after => {}
                _ => return false,
            }
        }
        if let Some(before) = self.before {
            match entry.meta.modified {
                Some(m) if m < before => {}
                _ => return false,
            }
        }
        true
    }
}

/// Result of one search: ranked page plus the full match count.
#[derive(Debug, Default, PartialEq)]
pub struct SearchOutcome {
    /// Up to [`MAX_RESULTS`] matches, best first.
    pub results: Vec<crate::filesystem::EntryMeta>,
    /// Total number of matches before the cap.
    pub total: usize,
    /// True when `results` was cut off at [`MAX_RESULTS`].
    pub capped: bool,
}

/// Run a query against the index: filter, rank, cap.
pub fn search(index: &FileIndex, query: &Query) -> SearchOutcome {
    if query.is_empty() {
        return SearchOutcome::default();
    }
    let mut matched: Vec<(&IndexEntry, u8)> = index
        .entries
        .iter()
        .filter(|e| query.matches(e))
        .map(|e| (e, rank(query, e)))
        .collect();

    let total = matched.len();
    // Best rank first; ties → shorter names first, then alphabetical.
    matched.sort_by(|a, b| {
        a.1.cmp(&b.1)
            .then_with(|| a.0.name_lower.len().cmp(&b.0.name_lower.len()))
            .then_with(|| a.0.name_lower.cmp(&b.0.name_lower))
    });
    let capped = total > MAX_RESULTS;
    let results = matched
        .into_iter()
        .take(MAX_RESULTS)
        .map(|(e, _)| e.meta.clone())
        .collect();
    SearchOutcome {
        results,
        total,
        capped,
    }
}

/// 0 = exact filename, 1 = prefix, 2 = substring (filter-only queries rank 2
/// so real name matches always float up when terms exist).
fn rank(query: &Query, entry: &IndexEntry) -> u8 {
    if query.terms.is_empty() {
        return 2;
    }
    if query.terms.len() == 1 && entry.name_lower == query.terms[0] {
        return 0;
    }
    if query.terms.iter().all(|t| entry.name_lower.starts_with(t.as_str())) {
        1
    } else {
        2
    }
}

/// `>10mb` / `<200kb` / `50` → (op, bytes). Bare numbers mean exact size
/// (`=`); malformed input returns None and the token stays a plain term.
fn parse_size_filter(rest: &str) -> Option<(char, u64)> {
    let (op, tail) = match rest.chars().next()? {
        '>' => ('>', &rest[1..]),
        '<' => ('<', &rest[1..]),
        '=' => ('=', rest),
        _ => ('=', rest),
    };
    let tail = tail.trim_start_matches('=');
    let digits_end = tail
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(tail.len());
    let (num, unit) = tail.split_at(digits_end);
    let value: f64 = num.parse().ok()?;
    let mult: f64 = match unit.trim() {
        "" => 1.0,
        "b" => 1.0,
        "k" | "kb" | "kib" => 1024.0,
        "m" | "mb" | "mib" => 1024.0 * 1024.0,
        "g" | "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((op, (value * mult) as u64))
}

/// `YYYY-MM-DD` → UTC midnight.
fn parse_date(s: &str) -> Option<SystemTime> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let y: i32 = parts[0].parse().ok()?;
    let m: u32 = parts[1].parse().ok()?;
    let d: u32 = parts[2].parse().ok()?;
    let days = days_from_civil(y, m, d)?;
    Some(UNIX_EPOCH + Duration::from_secs(days * 86_400))
}

/// Howard Hinnant's `days_from_civil` — days since 1970-01-01.
fn days_from_civil(y: i32, m: u32, d: u32) -> Option<u64> {
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = y - (m <= 2) as i32;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let doy = (153 * (m as i32 + if m > 2 { -3 } else { 9 }) + 2) / 5 + d as i32 - 1;
    let doe = yoe as i32 * 365 + yoe as i32 / 4 - yoe as i32 / 100 + doy;
    let days = era as i64 * 146_097 + doe as i64 - 719_468;
    if days < 0 {
        None
    } else {
        Some(days as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filesystem::EntryMeta;
    use std::path::PathBuf;
    use std::time::UNIX_EPOCH;

    fn entry(name: &str, size: u64, is_dir: bool, modified: Option<SystemTime>) -> IndexEntry {
        IndexEntry {
            name_lower: name.to_lowercase(),
            meta: EntryMeta {
                name: name.to_string(),
                path: PathBuf::from("/home/user").join(name),
                is_dir,
                size,
                modified,
            },
        }
    }

    fn index_of(entries: Vec<IndexEntry>) -> FileIndex {
        FileIndex {
            entries,
            roots: vec![PathBuf::from("/home/user")],
            truncated: false,
            generation: 1,
        }
    }

    #[test]
    fn parse_terms_and_filters() {
        let q = Query::parse("Report ext:pdf size:>2mb after:2026-01-01");
        assert_eq!(q.terms, vec!["report".to_string()]);
        assert_eq!(q.ext.as_deref(), Some("pdf"));
        assert_eq!(q.size_min, Some(2 * 1024 * 1024 + 1));
        assert!(q.after.is_some());
        assert!(!q.is_empty());
    }

    #[test]
    fn parse_size_units() {
        assert_eq!(Query::parse("size:<200kb").size_max, Some(200 * 1024 - 1));
        assert_eq!(
            Query::parse("size:>1.5mb").size_min,
            Some((1.5 * 1024.0 * 1024.0) as u64 + 1)
        );
        assert_eq!(Query::parse("size:>50").size_min, Some(51));
    }

    #[test]
    fn parse_unknown_filter_is_a_term() {
        let q = Query::parse("foo:bar");
        assert_eq!(q.terms, vec!["foo:bar".to_string()]);
        assert!(q.ext.is_none());
    }

    #[test]
    fn parse_dates_utc_midnight() {
        let q = Query::parse("after:1970-01-02");
        assert_eq!(q.after, Some(UNIX_EPOCH + Duration::from_secs(86_400)));
        assert!(Query::parse("after:2026-13-40").after.is_none());
    }

    #[test]
    fn search_is_case_insensitive_and_ands_terms() {
        let index = index_of(vec![
            entry("Notes.txt", 10, false, None),
            entry("notes-archive.txt", 10, false, None),
            entry("other.txt", 10, false, None),
        ]);
        let out = search(&index, &Query::parse("NOTES"));
        assert_eq!(out.total, 2);
        let out = search(&index, &Query::parse("notes archive"));
        assert_eq!(out.total, 1);
        assert_eq!(out.results[0].name, "notes-archive.txt");
    }

    #[test]
    fn search_ranks_exact_then_prefix_then_substring() {
        let index = index_of(vec![
            entry("x-report-final.doc", 1, false, None),
            entry("report", 1, false, None),
            entry("reporting.txt", 1, false, None),
        ]);
        let out = search(&index, &Query::parse("report"));
        let names: Vec<&str> = out.results.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["report", "reporting.txt", "x-report-final.doc"]);
    }

    #[test]
    fn search_filters_ext_size_and_date() {
        let old = UNIX_EPOCH + Duration::from_secs(1_000_000);
        let recent = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let index = index_of(vec![
            entry("a.txt", 500, false, Some(old)),
            entry("b.pdf", 5_000_000, false, Some(recent)),
            entry("folder.pdf", 0, true, Some(recent)),
        ]);
        assert_eq!(search(&index, &Query::parse("ext:pdf")).total, 2);
        assert_eq!(search(&index, &Query::parse("size:>1mb")).total, 1);
        assert_eq!(
            search(&index, &Query::parse("ext:pdf size:>1mb")).results[0].name,
            "b.pdf"
        );
        // b.pdf and folder.pdf both carry the recent timestamp.
        assert_eq!(search(&index, &Query::parse("after:2000-01-01")).total, 2);
        // Only a.txt predates 2000 (dirs are excluded by size filters but
        // not by date — folder.pdf is recent, a.txt is the lone old file).
        assert_eq!(search(&index, &Query::parse("before:2000-01-01")).total, 1);
        assert_eq!(
            search(&index, &Query::parse("ext:pdf after:2000-01-01")).total,
            2
        );
    }

    #[test]
    fn search_caps_results_but_counts_all() {
        let entries = (0..600).map(|i| entry(&format!("cap{i:03}.txt"), 1, false, None)).collect();
        let index = index_of(entries);
        let out = search(&index, &Query::parse("cap"));
        assert_eq!(out.results.len(), MAX_RESULTS);
        assert_eq!(out.total, 600);
        assert!(out.capped);
        // Shortest names first within the same rank: cap000 …
        assert_eq!(out.results[0].name, "cap000.txt");
    }

    #[test]
    fn empty_query_returns_nothing() {
        let index = index_of(vec![entry("a.txt", 1, false, None)]);
        assert_eq!(search(&index, &Query::default()), SearchOutcome::default());
        assert_eq!(search(&index, &Query::parse("   ")).total, 0);
    }
}
