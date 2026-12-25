//! Marks while the text under them changes.

use std::ops::Range;

use crate::scene::{Mark, MarkFlags};

/// The text as runs that cover it whole, with the flags of each run (none for
/// plain text). Editing a text is cutting and inserting runs.
fn runs(len: usize, marks: &[Mark]) -> Vec<(Range<usize>, MarkFlags)> {
    let mut out = Vec::new();
    let mut at = 0;
    for mark in marks {
        let start = mark.range.start.min(len);
        let end = mark.range.end.min(len);
        if start < at || end <= start {
            continue;
        }
        if start > at {
            out.push((at..start, MarkFlags::NONE));
        }
        out.push((start..end, mark.flags));
        at = end;
    }
    if at < len {
        out.push((at..len, MarkFlags::NONE));
    }
    out
}

/// The marks of a text from its runs: neighbouring runs of equal flags are one
/// mark and plain runs are none.
fn marks_of(runs: Vec<(Range<usize>, MarkFlags)>) -> Vec<Mark> {
    let mut out: Vec<Mark> = Vec::new();
    for (range, flags) in runs {
        if flags.is_empty() || range.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.range.end == range.start && last.flags == flags => {
                last.range.end = range.end;
            }
            _ => out.push(Mark { range, flags }),
        }
    }
    out
}

/// The marks after `removed` of a text of `len` bytes is replaced by `inserted`
/// bytes that carry `flags`.
pub(crate) fn replace(
    len: usize,
    marks: &[Mark],
    removed: Range<usize>,
    inserted: usize,
    flags: MarkFlags,
) -> Vec<Mark> {
    let mut out: Vec<(Range<usize>, MarkFlags)> = Vec::new();
    for (range, run_flags) in runs(len, marks) {
        if range.start < removed.start {
            out.push((range.start..range.end.min(removed.start), run_flags));
        }
    }
    out.push((removed.start..removed.start + inserted, flags));
    for (range, run_flags) in runs(len, marks) {
        if range.end > removed.end {
            let start = range.start.max(removed.end);
            let shift = |at: usize| at - removed.end + removed.start + inserted;
            out.push((shift(start)..shift(range.end), run_flags));
        }
    }
    marks_of(out)
}

/// The marks of `marks` that lie in `range`, moved so that the range starts at 0.
pub(crate) fn slice(marks: &[Mark], range: Range<usize>) -> Vec<Mark> {
    marks
        .iter()
        .filter_map(|mark| {
            let start = mark.range.start.max(range.start);
            let end = mark.range.end.min(range.end);
            (start < end).then(|| Mark {
                range: start - range.start..end - range.start,
                flags: mark.flags,
            })
        })
        .collect()
}

/// `marks` moved forward by `by` bytes.
pub(crate) fn shifted(marks: &[Mark], by: usize) -> Vec<Mark> {
    marks
        .iter()
        .map(|mark| Mark {
            range: mark.range.start + by..mark.range.end + by,
            flags: mark.flags,
        })
        .collect()
}

/// The marks of `first` followed by the marks of `second` (which is moved by
/// `offset`), with neighbouring marks of equal flags made one.
pub(crate) fn joined(first: &[Mark], second: &[Mark], offset: usize) -> Vec<Mark> {
    let mut out: Vec<(Range<usize>, MarkFlags)> = first
        .iter()
        .map(|mark| (mark.range.clone(), mark.flags))
        .collect();
    out.extend(
        shifted(second, offset)
            .into_iter()
            .map(|mark| (mark.range, mark.flags)),
    );
    marks_of(out)
}

/// The flags of the character that ends at `at`: what text typed there
/// carries. At the start of a text it is none.
pub(crate) fn flags_before(marks: &[Mark], at: usize) -> MarkFlags {
    marks
        .iter()
        .find(|mark| mark.range.start < at && at <= mark.range.end)
        .map_or(MarkFlags::NONE, |mark| mark.flags)
}

/// The flags of every byte of `range`, as runs: the marks inside it with the
/// plain gaps between them.
pub(crate) fn flags_in(
    len: usize,
    marks: &[Mark],
    range: Range<usize>,
) -> Vec<(Range<usize>, MarkFlags)> {
    runs(len, marks)
        .into_iter()
        .filter_map(|(run, flags)| {
            let start = run.start.max(range.start);
            let end = run.end.min(range.end);
            (start < end).then_some((start..end, flags))
        })
        .collect()
}

/// `marks` with `flag` set (or cleared) over `range`.
pub(crate) fn with_flag(
    len: usize,
    marks: &[Mark],
    range: Range<usize>,
    flag: MarkFlags,
    set: bool,
) -> Vec<Mark> {
    let out = runs(len, marks)
        .into_iter()
        .flat_map(|(run, flags)| {
            let inside = run.start.max(range.start)..run.end.min(range.end);
            if inside.start >= inside.end {
                return vec![(run, flags)];
            }
            let changed = if set {
                flags.with(flag)
            } else {
                flags.without(flag)
            };
            let mut parts = Vec::new();
            if run.start < inside.start {
                parts.push((run.start..inside.start, flags));
            }
            parts.push((inside.clone(), changed));
            if inside.end < run.end {
                parts.push((inside.end..run.end, flags));
            }
            parts
        })
        .collect();
    marks_of(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(range: Range<usize>, flags: MarkFlags) -> Mark {
        Mark { range, flags }
    }

    #[test]
    fn typing_inside_a_run_grows_it() {
        let marks = [mark(2..6, MarkFlags::BOLD)];
        let after = replace(10, &marks, 4..4, 3, MarkFlags::BOLD);
        assert_eq!(after, vec![mark(2..9, MarkFlags::BOLD)]);
    }

    #[test]
    fn plain_text_typed_inside_a_run_splits_it() {
        let marks = [mark(2..6, MarkFlags::BOLD)];
        let after = replace(10, &marks, 4..4, 3, MarkFlags::NONE);
        assert_eq!(
            after,
            vec![mark(2..4, MarkFlags::BOLD), mark(7..9, MarkFlags::BOLD)]
        );
    }

    #[test]
    fn a_mark_that_covers_only_removed_text_vanishes() {
        let marks = [mark(2..4, MarkFlags::ITALIC), mark(6..8, MarkFlags::BOLD)];
        let after = replace(10, &marks, 1..5, 0, MarkFlags::NONE);
        assert_eq!(after, vec![mark(2..4, MarkFlags::BOLD)]);
    }

    #[test]
    fn a_mark_cut_at_one_end_keeps_the_other_part() {
        let marks = [mark(2..8, MarkFlags::BOLD)];
        assert_eq!(
            replace(10, &marks, 0..4, 0, MarkFlags::NONE),
            vec![mark(0..4, MarkFlags::BOLD)]
        );
        assert_eq!(
            replace(10, &marks, 6..10, 0, MarkFlags::NONE),
            vec![mark(2..6, MarkFlags::BOLD)]
        );
    }

    #[test]
    fn text_typed_after_a_run_takes_its_flags_only_when_asked() {
        let marks = [mark(0..3, MarkFlags::ITALIC)];
        assert_eq!(flags_before(&marks, 3), MarkFlags::ITALIC);
        assert_eq!(flags_before(&marks, 0), MarkFlags::NONE);
        assert_eq!(flags_before(&marks, 4), MarkFlags::NONE);
    }

    #[test]
    fn setting_and_clearing_a_flag_over_a_range() {
        let marks = [mark(0..4, MarkFlags::BOLD)];
        let set = with_flag(8, &marks, 2..6, MarkFlags::ITALIC, true);
        assert_eq!(
            set,
            vec![
                mark(0..2, MarkFlags::BOLD),
                mark(2..4, MarkFlags::BOLD.with(MarkFlags::ITALIC)),
                mark(4..6, MarkFlags::ITALIC),
            ]
        );
        let cleared = with_flag(8, &set, 0..8, MarkFlags::BOLD, false);
        assert_eq!(cleared, vec![mark(2..6, MarkFlags::ITALIC)]);
    }

    #[test]
    fn joined_marks_of_equal_flags_are_one_mark() {
        let first = [mark(0..3, MarkFlags::BOLD)];
        let second = [mark(0..2, MarkFlags::BOLD)];
        assert_eq!(
            joined(&first, &second, 3),
            vec![mark(0..5, MarkFlags::BOLD)]
        );
    }
}
