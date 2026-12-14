use std::ops::Range;

/// UTF-8 byte offset in normalized document source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceByte(usize);

impl SourceByte {
    pub const fn new(value: usize) -> Self {
        Self(value)
    }

    pub const fn get(self) -> usize {
        self.0
    }
}

/// Converts an existing raw UTF-8 range at a source-edit API boundary.
pub fn source_range(range: Range<usize>) -> Range<SourceByte> {
    SourceByte::new(range.start)..SourceByte::new(range.end)
}

/// A source replacement guarded by the bytes observed when it was created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Splice {
    pub range: Range<SourceByte>,
    pub expected: String,
    pub insert: String,
}

/// A checked edit and its inverse, whose ranges address the edited source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedEdits {
    pub content: String,
    pub inverse: Vec<Splice>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentTransaction {
    pub base_revision: u64,
    pub edits: Vec<Splice>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionedAppliedEdits {
    pub revision: u64,
    pub applied: AppliedEdits,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    InvalidRange,
    OverlappingRanges,
    StaleContent,
    StaleRevision,
    RevisionOverflow,
}

pub fn apply_transaction(
    source: &str,
    current_revision: u64,
    transaction: &DocumentTransaction,
) -> Result<VersionedAppliedEdits, EditError> {
    if transaction.base_revision != current_revision {
        return Err(EditError::StaleRevision);
    }
    let applied = apply_splices(source, &transaction.edits)?;
    let revision = if transaction.edits.is_empty() {
        current_revision
    } else {
        current_revision
            .checked_add(1)
            .ok_or(EditError::RevisionOverflow)?
    };
    Ok(VersionedAppliedEdits { revision, applied })
}

/// Validates every splice before applying any, then returns reverse edits.
pub fn apply_splices(source: &str, edits: &[Splice]) -> Result<AppliedEdits, EditError> {
    let mut ordered: Vec<_> = edits.iter().collect();
    ordered.sort_by_key(|edit| (edit.range.start, edit.range.end));

    let mut previous_end = SourceByte::new(0);
    let mut previous_start = None;
    let mut previous_was_empty = false;
    for (index, edit) in ordered.iter().enumerate() {
        if edit.range.start > edit.range.end
            || edit.range.end.get() > source.len()
            || !source.is_char_boundary(edit.range.start.get())
            || !source.is_char_boundary(edit.range.end.get())
        {
            return Err(EditError::InvalidRange);
        }
        if index > 0
            && (edit.range.start < previous_end
                || (edit.range.is_empty()
                    && previous_was_empty
                    && previous_start == Some(edit.range.start)))
        {
            return Err(EditError::OverlappingRanges);
        }
        if source.get(edit.range.start.get()..edit.range.end.get()) != Some(edit.expected.as_str())
        {
            return Err(EditError::StaleContent);
        }
        previous_end = edit.range.end;
        previous_start = Some(edit.range.start);
        previous_was_empty = edit.range.is_empty();
    }

    let mut content = source.to_owned();
    let mut inverse = Vec::with_capacity(ordered.len());
    let mut shift: isize = 0;
    for edit in &ordered {
        let start = (edit.range.start.get() as isize + shift) as usize;
        let end = start + edit.insert.len();
        inverse.push(Splice {
            range: SourceByte::new(start)..SourceByte::new(end),
            expected: edit.insert.clone(),
            insert: edit.expected.clone(),
        });
        shift += edit.insert.len() as isize - edit.expected.len() as isize;
    }
    for edit in ordered.iter().rev() {
        content.replace_range(edit.range.start.get()..edit.range.end.get(), &edit.insert);
    }
    inverse.reverse();
    Ok(AppliedEdits { content, inverse })
}

/// Validates every splice before mutating the existing source buffer.
/// Returns reverse edits in the updated source's coordinate system.
pub fn apply_splices_in_place(
    source: &mut String,
    edits: &[Splice],
) -> Result<Vec<Splice>, EditError> {
    let mut ordered: Vec<_> = edits.iter().collect();
    ordered.sort_by_key(|edit| (edit.range.start, edit.range.end));

    let mut previous_end = SourceByte::new(0);
    let mut previous_start = None;
    let mut previous_was_empty = false;
    for (index, edit) in ordered.iter().enumerate() {
        if edit.range.start > edit.range.end
            || edit.range.end.get() > source.len()
            || !source.is_char_boundary(edit.range.start.get())
            || !source.is_char_boundary(edit.range.end.get())
        {
            return Err(EditError::InvalidRange);
        }
        if index > 0
            && (edit.range.start < previous_end
                || (edit.range.is_empty()
                    && previous_was_empty
                    && previous_start == Some(edit.range.start)))
        {
            return Err(EditError::OverlappingRanges);
        }
        if source.get(edit.range.start.get()..edit.range.end.get()) != Some(edit.expected.as_str())
        {
            return Err(EditError::StaleContent);
        }
        previous_end = edit.range.end;
        previous_start = Some(edit.range.start);
        previous_was_empty = edit.range.is_empty();
    }

    let mut inverse = Vec::with_capacity(ordered.len());
    let mut shift: isize = 0;
    for edit in &ordered {
        let start = (edit.range.start.get() as isize + shift) as usize;
        let end = start + edit.insert.len();
        inverse.push(Splice {
            range: SourceByte::new(start)..SourceByte::new(end),
            expected: edit.insert.clone(),
            insert: edit.expected.clone(),
        });
        shift += edit.insert.len() as isize - edit.expected.len() as isize;
    }
    for edit in ordered.iter().rev() {
        source.replace_range(edit.range.start.get()..edit.range.end.get(), &edit.insert);
    }
    inverse.reverse();
    Ok(inverse)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn splice(range: Range<usize>, expected: &str, insert: &str) -> Splice {
        Splice {
            range: SourceByte::new(range.start)..SourceByte::new(range.end),
            expected: expected.into(),
            insert: insert.into(),
        }
    }

    #[test]
    fn applies_multiple_splices_and_returns_inverse() {
        let source = "one two three";
        let edits = [splice(0..3, "one", "1"), splice(8..13, "three", "3")];
        let applied = apply_splices(source, &edits).unwrap();
        assert_eq!(applied.content, "1 two 3");
        assert_eq!(
            apply_splices(&applied.content, &applied.inverse)
                .unwrap()
                .content,
            source
        );
    }

    #[test]
    fn in_place_splices_match_copying_path_and_are_atomic() {
        let initial = "one two three";
        let edits = [splice(0..3, "one", "1"), splice(8..13, "three", "3")];
        let expected = apply_splices(initial, &edits).unwrap();
        let mut source = initial.to_owned();
        let inverse = apply_splices_in_place(&mut source, &edits).unwrap();
        assert_eq!(source, expected.content);
        assert_eq!(inverse, expected.inverse);
        apply_splices_in_place(&mut source, &inverse).unwrap();
        assert_eq!(source, initial);

        let mut unchanged = "abcd".to_owned();
        assert_eq!(
            apply_splices_in_place(
                &mut unchanged,
                &[splice(0..2, "ab", "x"), splice(1..3, "bc", "y")],
            ),
            Err(EditError::OverlappingRanges)
        );
        assert_eq!(unchanged, "abcd");
    }

    #[test]
    fn rejects_stale_overlapping_and_non_boundary_ranges_atomically() {
        assert_eq!(
            apply_splices("abc", &[splice(0..1, "x", "y")]),
            Err(EditError::StaleContent)
        );
        assert_eq!(
            apply_splices("abcd", &[splice(0..2, "ab", "x"), splice(1..3, "bc", "y")]),
            Err(EditError::OverlappingRanges)
        );
        assert_eq!(
            apply_splices("ab", &[splice(1..1, "", "x"), splice(1..1, "", "y")]),
            Err(EditError::OverlappingRanges)
        );
        assert_eq!(
            apply_splices("ab", &[splice(1..1, "", "x"), splice(1..2, "b", "")])
                .unwrap()
                .content,
            "ax"
        );
        assert_eq!(
            apply_splices("é", &[splice(1..2, "", "x")]),
            Err(EditError::InvalidRange)
        );
    }

    #[test]
    fn transactions_require_current_revision_and_advance_once() {
        let transaction = DocumentTransaction {
            base_revision: 4,
            edits: vec![splice(1..2, "b", "B"), splice(2..3, "c", "C")],
        };
        assert_eq!(
            apply_transaction("abc", 3, &transaction),
            Err(EditError::StaleRevision)
        );
        let result = apply_transaction("abc", 4, &transaction).unwrap();
        assert_eq!(result.revision, 5);
        assert_eq!(result.applied.content, "aBC");
        let empty = DocumentTransaction {
            base_revision: 5,
            edits: Vec::new(),
        };
        assert_eq!(apply_transaction("aBC", 5, &empty).unwrap().revision, 5);
    }
}
