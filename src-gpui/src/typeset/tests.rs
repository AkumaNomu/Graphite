#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::typeset::code::highlight_code;
    use crate::typeset::document_model::{
        Block, Inline, InlineMark, InlineSourceKind, SourceAffinity, VisibleByte,
        update_task_marker,
    };
    use crate::typeset::link_policy::{LinkClassification, classify_link};
    use crate::typeset::markdown::{
        mapped_cross_paragraph_splice, mapped_cross_paragraph_styles_preserved,
        mapped_list_split_splice, mapped_multiline_insert, mapped_source_splices,
        mapped_style_range_preserved, parse_markdown_to_document,
        parse_markdown_to_document_mapped, prepare_local_paragraph_patch, reparse_local_paragraph,
        split_multiline_paste, toggle_task_marker,
    };
    use crate::typeset::math::render_math_tex;
    use crate::typeset::mermaid::render_mermaid_diagram;
    use crate::typeset::pdf::{
        MAX_PDF_BITMAP_CACHE_BYTES, PdfCacheKey, PdfPageBitmap, PdfRotation, PdfViewerState,
    };
    use crate::typeset::plot::eval_math_expr;
    use crate::typeset::reader::TypesetDocumentCache;
    use crate::typeset::tabs::{DocumentKind, TypesetTab, normalize_pin_order};
    use crate::typeset::viz::parse_viz_block;

    #[test]
    fn parses_example_mdx_and_preserves_blocks() {
        let example_path = PathBuf::from("../examples/example.mdx");
        if !example_path.is_file() {
            return;
        }
        let source = std::fs::read_to_string(&example_path).expect("read example.mdx");
        let doc = parse_markdown_to_document(&source, "example.mdx");
        assert!(!doc.blocks.is_empty());
        assert!(!doc.outline.is_empty());
    }

    #[test]
    fn preserves_the_order_of_nested_inline_styles_inside_links() {
        let source = "[**strong _nested_**](guide.md)";
        let doc = parse_markdown_to_document(source, "test.md");
        let [Block::Paragraph { inlines, .. }] = doc.blocks.as_slice() else {
            panic!("expected a single paragraph");
        };
        assert_eq!(
            inlines,
            &[Inline::Link {
                text: vec![Inline::Strong(vec![
                    Inline::Text("strong ".into()),
                    Inline::Emphasis(vec![Inline::Text("nested".into())]),
                ])],
                href: "guide.md".into(),
            }]
        );
    }

    #[test]
    fn empty_markdown_and_trailing_newline_get_virtual_empty_paragraphs() {
        let empty = TypesetDocumentCache::build("tab", "", "Untitled", None);
        assert_eq!(empty.doc.blocks.len(), 1);
        assert!(matches!(
            &empty.doc.blocks[0],
            Block::Paragraph { inlines, source_range } if inlines.is_empty() && source_range == &(0..0)
        ));
        assert_eq!(empty.inline_source_maps.len(), 1);
        assert_eq!(empty.inline_source_maps[0].visible_text, "");
        assert!(empty.inline_source_maps[0].is_valid_for(""));

        let trailing = TypesetDocumentCache::build("tab", "text\n", "Untitled", None);
        assert!(
            matches!(trailing.doc.blocks.last(), Some(Block::Paragraph { inlines, .. }) if inlines.is_empty())
        );
        assert_eq!(
            trailing
                .inline_source_maps
                .last()
                .map(|map| map.visible_text.as_str()),
            Some("")
        );
        assert!(
            trailing
                .inline_source_maps
                .last()
                .unwrap()
                .is_valid_for("text\n")
        );
    }

    #[test]
    fn local_paragraph_reparse_matches_full_parse_and_shifts_following_ranges() {
        let source = concat!(
            "# Earlier\n\nfirst\n\neditable text\n\n",
            "**after** [link](https://example.test \"title\")\n\n",
            "## Later\n\n```rust\nfn main() {}\n```\n\nlast",
        );
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let map_index = before
            .inline_source_maps
            .iter()
            .position(|map| map.visible_text == "editable text")
            .expect("editable paragraph map");
        let map = &before.inline_source_maps[map_index];
        let block_index = before
            .document
            .blocks
            .iter()
            .position(|block| block.source_range().contains(&map.leaf_source.start.get()))
            .expect("editable paragraph block");
        let edits = mapped_source_splices(source, map, 8..8, " plain", SourceAffinity::Downstream)
            .expect("literal insertion maps");
        assert_eq!(edits.len(), 1);
        let applied = graphite_core::document_edits::apply_splices(source, &edits)
            .expect("literal insertion applies");
        let expected_visible = "editable plain text";
        let incremental = reparse_local_paragraph(
            source,
            &applied.content,
            "test.md",
            before.clone(),
            block_index,
            map_index,
            &edits[0],
            expected_visible,
        )
        .expect("plain paragraph uses local parser");
        let reference = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(incremental.document, reference.document);
        assert_eq!(
            incremental.inline_source_maps.len(),
            reference.inline_source_maps.len()
        );
        for (actual, expected) in incremental
            .inline_source_maps
            .iter()
            .zip(&reference.inline_source_maps)
        {
            assert_eq!(actual.visible_text, expected.visible_text);
            assert_eq!(actual.leaf_source, expected.leaf_source);
            assert_eq!(actual.segments, expected.segments);
            assert_eq!(actual.syntax, expected.syntax);
            assert!(actual.is_valid_for(&applied.content));
        }
        assert_eq!(incremental.document.outline, reference.document.outline);
    }

    #[test]
    fn deleting_final_character_keeps_an_editable_paragraph() {
        let source = "x\n\nnext";
        let mut before = parse_markdown_to_document_mapped(source, "test.md");
        let deletion = mapped_source_splices(
            source,
            &before.inline_source_maps[0],
            0..1,
            "",
            SourceAffinity::Downstream,
        )
        .unwrap()
        .remove(0);
        let patch = prepare_local_paragraph_patch(
            source,
            "test.md",
            &before.document,
            &before.inline_source_maps,
            0,
            0,
            &deletion,
            "",
        )
        .unwrap();
        assert!(patch.apply_to(&mut before.document, &mut before.inline_source_maps));
        let insertion = mapped_source_splices(
            "\n\nnext",
            &before.inline_source_maps[0],
            0..0,
            "y",
            SourceAffinity::Downstream,
        )
        .unwrap();
        assert_eq!(
            graphite_core::document_edits::apply_splices("\n\nnext", &insertion)
                .unwrap()
                .content,
            "y\n\nnext"
        );
    }

    #[test]
    fn local_paragraph_patch_matches_full_parse_without_document_snapshot() {
        let source = "# Title\n\nfirst paragraph\n\n**editable** text\n\nlast paragraph";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let map_index = before
            .inline_source_maps
            .iter()
            .position(|map| map.visible_text == "editable text")
            .expect("target map");
        let map = &before.inline_source_maps[map_index];
        let block_index = before
            .document
            .blocks
            .iter()
            .position(|block| block.source_range().contains(&map.leaf_source.start.get()))
            .expect("target block");
        let splice = mapped_source_splices(source, map, 4..4, "X", SourceAffinity::Downstream)
            .expect("mapped insertion")
            .remove(0);
        let expected_visible = "editXable text";
        let patch = prepare_local_paragraph_patch(
            source,
            "test.md",
            &before.document,
            &before.inline_source_maps,
            block_index,
            map_index,
            &splice,
            expected_visible,
        )
        .expect("ordinary paragraph patch");

        let mut document = before.document.clone();
        let mut maps = before.inline_source_maps.clone();
        assert!(patch.apply_to(&mut document, &mut maps));
        let applied =
            graphite_core::document_edits::apply_splices(source, std::slice::from_ref(&splice))
                .expect("source splice");
        let reference = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(document, reference.document);
        assert_eq!(maps.len(), reference.inline_source_maps.len());
        for (actual, expected) in maps.iter().zip(&reference.inline_source_maps) {
            assert_eq!(actual.visible_text, expected.visible_text);
            assert_eq!(actual.leaf_source, expected.leaf_source);
            assert_eq!(actual.segments, expected.segments);
            assert!(actual.is_valid_for(&applied.content));
        }
    }

    #[test]
    fn plain_paragraph_local_parser_rejects_inline_and_structural_syntax() {
        for (source, insertion) in [("plain text", "*"), ("plain text", "# ")] {
            let before = parse_markdown_to_document_mapped(source, "test.md");
            let map = &before.inline_source_maps[0];
            let edits =
                mapped_source_splices(source, map, 0..0, insertion, SourceAffinity::Downstream)
                    .expect("source insertion maps");
            let applied = graphite_core::document_edits::apply_splices(source, &edits)
                .expect("source insertion applies");
            assert!(
                reparse_local_paragraph(
                    source,
                    &applied.content,
                    "test.md",
                    before.clone(),
                    0,
                    0,
                    &edits[0],
                    &format!("{insertion}{}", map.visible_text),
                )
                .is_none()
            );
        }
    }

    #[test]
    fn formatted_paragraph_literal_typing_uses_local_parser_and_preserves_marks() {
        let source =
            "Earlier *mark*.\n\nbefore **bold** after [link](https://example.test \"title\")";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let map_index = before
            .inline_source_maps
            .iter()
            .position(|map| map.visible_text.starts_with("before "))
            .expect("formatted paragraph map");
        let map = &before.inline_source_maps[map_index];
        let block_index = before
            .document
            .blocks
            .iter()
            .position(|block| block.source_range().contains(&map.leaf_source.start.get()))
            .expect("formatted paragraph block");
        let bold_start = map.visible_text.find("bold").expect("bold label");
        let edits = mapped_source_splices(
            source,
            map,
            bold_start + 2..bold_start + 2,
            "x",
            SourceAffinity::Downstream,
        )
        .expect("bold text insertion maps");
        assert_eq!(edits.len(), 1);
        let applied = graphite_core::document_edits::apply_splices(source, &edits)
            .expect("bold text insertion applies");
        let expected_visible = "before boxld after link";
        let incremental = reparse_local_paragraph(
            source,
            &applied.content,
            "test.md",
            before.clone(),
            block_index,
            map_index,
            &edits[0],
            expected_visible,
        )
        .expect("formatted paragraph uses local parser");
        let reference = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(incremental.document, reference.document);
        assert_eq!(
            incremental.inline_source_maps[map_index],
            reference.inline_source_maps[map_index]
        );
        assert!(crate::typeset::markdown::mapped_replacement_matches(
            source,
            &applied.content,
            map,
            &incremental.inline_source_maps[map_index],
            bold_start + 2..bold_start + 2,
            "x",
            SourceAffinity::Downstream,
        ));
    }

    #[test]
    #[ignore = "manual synthetic Markdown parser scaling benchmark"]
    fn benchmark_local_paragraph_reparse_against_full_parse() {
        use std::time::Instant;

        for target_bytes in [100_000, 1_000_000] {
            let mut source = String::with_capacity(target_bytes + 512);
            let paragraph = format!("paragraph {}\n\n", "ordinary text ".repeat(9));
            while source.len() < target_bytes {
                source.push_str(&paragraph);
            }
            let source_bytes = source.len();
            let before = parse_markdown_to_document_mapped(&source, "benchmark.md");
            let map_index = before.inline_source_maps.len() / 2;
            let map = &before.inline_source_maps[map_index];
            let block_index = before
                .document
                .blocks
                .iter()
                .position(|block| block.source_range().contains(&map.leaf_source.start.get()))
                .expect("benchmark paragraph block");
            let caret = map.visible_text.len() / 2;
            let edits =
                mapped_source_splices(&source, map, caret..caret, "x", SourceAffinity::Downstream)
                    .expect("benchmark insertion maps");
            let applied = graphite_core::document_edits::apply_splices(&source, &edits)
                .expect("benchmark insertion applies");
            let expected_visible = format!(
                "{}x{}",
                &map.visible_text[..caret],
                &map.visible_text[caret..]
            );
            let mut local_micros = Vec::with_capacity(5);
            let mut patch_micros = Vec::with_capacity(5);
            let mut full_micros = Vec::with_capacity(5);
            for _ in 0..5 {
                let local_started = Instant::now();
                let local_input = before.clone();
                let local = reparse_local_paragraph(
                    &source,
                    &applied.content,
                    "benchmark.md",
                    local_input,
                    block_index,
                    map_index,
                    &edits[0],
                    &expected_visible,
                )
                .expect("benchmark local parse accepted");
                local_micros.push(local_started.elapsed().as_micros());

                // Clone mutable cache state before timing. The interactive path owns these
                // values and applies the prepared block/map patch in place.
                let mut patched_document = before.document.clone();
                let mut patched_maps = before.inline_source_maps.clone();
                let patch_started = Instant::now();
                let patch = prepare_local_paragraph_patch(
                    &source,
                    "benchmark.md",
                    &patched_document,
                    &patched_maps,
                    block_index,
                    map_index,
                    &edits[0],
                    &expected_visible,
                )
                .expect("benchmark local patch accepted");
                assert!(patch.apply_to(&mut patched_document, &mut patched_maps));
                patch_micros.push(patch_started.elapsed().as_micros());
                let full_started = Instant::now();
                let _before_full_parse = before.clone();
                let full = parse_markdown_to_document_mapped(&applied.content, "benchmark.md");
                full_micros.push(full_started.elapsed().as_micros());
                assert_eq!(local.document, full.document);
                assert_eq!(local.inline_source_maps, full.inline_source_maps);
                assert_eq!(patched_document, full.document);
                assert_eq!(patched_maps, full.inline_source_maps);
            }
            local_micros.sort_unstable();
            patch_micros.sort_unstable();
            full_micros.sort_unstable();
            println!(
                "bytes={source_bytes} snapshot_local_p50_us={} in_place_patch_p50_us={} full_p50_us={}",
                local_micros[local_micros.len() / 2],
                patch_micros[patch_micros.len() / 2],
                full_micros[full_micros.len() / 2]
            );
        }
    }

    #[test]
    fn mapped_parse_tracks_literal_and_marked_source_bytes() {
        let source = "A **bold** Z";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        assert_eq!(
            mapped.document,
            parse_markdown_to_document(source, "test.md")
        );
        let [leaf] = mapped.inline_source_maps.as_slice() else {
            panic!("expected one inline source map");
        };
        assert_eq!(leaf.visible_text, "A bold Z");
        let strong_id = leaf
            .syntax
            .iter()
            .find(|span| span.mark == InlineMark::Strong)
            .unwrap()
            .id;
        let bold: Vec<_> = leaf
            .segments
            .iter()
            .filter(|segment| segment.marks.contains(&strong_id))
            .collect();
        assert_eq!(
            &source
                [bold.first().unwrap().source.start.get()..bold.last().unwrap().source.end.get()],
            "bold"
        );
        assert_eq!(
            &leaf.visible_text
                [bold.first().unwrap().visible.start..bold.last().unwrap().visible.end],
            "bold"
        );
        assert!(
            bold.iter()
                .all(|segment| segment.kind == InlineSourceKind::Literal)
        );
        let syntax = leaf.syntax.first().unwrap();
        assert_eq!(
            &source[syntax.opening.start.get()..syntax.opening.end.get()],
            "**"
        );
        assert_eq!(
            &source[syntax.closing.start.get()..syntax.closing.end.get()],
            "**"
        );
        assert_eq!(
            leaf.source_at_visible(VisibleByte::new(6), SourceAffinity::Upstream)
                .map(|source| source.get()),
            Some(8)
        );
        assert_eq!(
            leaf.source_at_visible(VisibleByte::new(6), SourceAffinity::Downstream)
                .map(|source| source.get()),
            Some(10)
        );
    }

    #[test]
    fn cross_paragraph_splice_joins_plain_paragraphs_without_touching_edges() {
        let source = "First para\n\nSecond para";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        assert_eq!(before.inline_source_maps.len(), 2);
        let cross = mapped_cross_paragraph_splice(
            source,
            &before.document,
            &before.inline_source_maps,
            0,
            1,
            6,
            SourceAffinity::Downstream,
            7,
            SourceAffinity::Upstream,
            "joined ",
        )
        .expect("plain adjacent paragraphs support replacement");
        let applied = graphite_core::document_edits::apply_splices(source, &cross.splices)
            .expect("cross paragraph splice applies");
        let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(
            after.inline_source_maps[0].visible_text,
            "First joined para"
        );
        assert_eq!(after.document.blocks.len(), 1);
    }

    #[test]
    fn cross_paragraph_splice_keeps_unselected_inline_marks() {
        let source = "**First bold**\n\nSecond";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let cross = mapped_cross_paragraph_splice(
            source,
            &before.document,
            &before.inline_source_maps,
            0,
            1,
            6,
            SourceAffinity::Downstream,
            0,
            SourceAffinity::Upstream,
            "X",
        )
        .expect("inline marks outside selection remain editable");
        let applied = graphite_core::document_edits::apply_splices(source, &cross.splices)
            .expect("cross paragraph splice applies");
        assert_eq!(applied.content, "**First X**Second");
        let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(after.inline_source_maps[0].visible_text, "First XSecond");
        assert!(mapped_cross_paragraph_styles_preserved(
            &before.inline_source_maps[0],
            &before.inline_source_maps[1],
            &after.inline_source_maps[0],
            source,
            &applied.content,
            6,
            0,
            7,
        ));
        let Block::Paragraph { inlines, .. } = &after.document.blocks[0] else {
            panic!("joined block remains a paragraph");
        };
        assert!(matches!(inlines.first(), Some(Inline::Strong(_))));
    }

    #[test]
    fn cross_paragraph_splice_rejects_list_content() {
        let source = "- first\n- second";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        assert!(mapped.inline_source_maps.len() > 1);
        assert!(
            mapped_cross_paragraph_splice(
                source,
                &mapped.document,
                &mapped.inline_source_maps,
                0,
                mapped.inline_source_maps.len() - 1,
                0,
                SourceAffinity::Downstream,
                mapped
                    .inline_source_maps
                    .last()
                    .map_or(0, |map| map.visible_text.len()),
                SourceAffinity::Upstream,
                "replacement",
            )
            .is_err()
        );
    }

    #[test]
    fn multiline_plain_paragraph_paste_creates_structural_paragraphs() {
        let source = "alpha beta";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let splices = mapped_source_splices(
            source,
            &before.inline_source_maps[0],
            6..6,
            "first\n\nsecond",
            SourceAffinity::Downstream,
        )
        .expect("paragraph boundary insertion maps");
        let applied = graphite_core::document_edits::apply_splices(source, &splices)
            .expect("paragraph paste applies");
        let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(after.document.blocks.len(), 2);
        assert_eq!(after.inline_source_maps.len(), 2);
        assert_eq!(after.inline_source_maps[0].visible_text, "alpha first");
        assert_eq!(after.inline_source_maps[1].visible_text, "secondbeta");
    }

    #[test]
    fn multiline_paste_preserves_inline_marks_outside_the_insertion() {
        let source = "**bold** tail";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let splices = mapped_source_splices(
            source,
            &before.inline_source_maps[0],
            5..5,
            "one\n\ntwo",
            SourceAffinity::Downstream,
        )
        .expect("plain insertion point maps in a formatted paragraph");
        let applied = graphite_core::document_edits::apply_splices(source, &splices)
            .expect("multiline paste applies");
        let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(after.inline_source_maps[0].visible_text, "bold one");
        assert_eq!(after.inline_source_maps[1].visible_text, "twotail");
        assert!(mapped_style_range_preserved(
            &before.inline_source_maps[0],
            &after.inline_source_maps[0],
            source,
            &applied.content,
            0..5,
            0,
        ));
        assert!(mapped_style_range_preserved(
            &before.inline_source_maps[0],
            &after.inline_source_maps[1],
            source,
            &applied.content,
            5..9,
            3,
        ));
    }

    #[test]
    fn multiline_paste_inside_a_mark_reopens_that_mark_per_paragraph() {
        let source = "**bold tail**";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let map = &before.inline_source_maps[0];
        let parts = ["one", "two"];
        let insertion =
            mapped_multiline_insert(source, map, 4, SourceAffinity::Downstream, &parts, true)
                .expect("mapped formatting can span inserted paragraphs");
        assert!(insertion.inherits_marks);
        assert_eq!(insertion.source_text, "one**\n\n**two");
        let splices = mapped_source_splices(
            source,
            map,
            4..4,
            &insertion.source_text,
            SourceAffinity::Downstream,
        )
        .expect("marked insertion point maps");
        let applied = graphite_core::document_edits::apply_splices(source, &splices)
            .expect("multiline paste applies");
        let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(after.inline_source_maps[0].visible_text, "boldone");
        assert_eq!(after.inline_source_maps[1].visible_text, "two tail");
        assert!(mapped_style_range_preserved(
            map,
            &after.inline_source_maps[0],
            source,
            &applied.content,
            0..4,
            0,
        ));
        assert!(mapped_style_range_preserved(
            map,
            &after.inline_source_maps[1],
            source,
            &applied.content,
            4..9,
            3,
        ));
    }

    #[test]
    fn multiline_paste_inside_a_link_reopens_the_same_destination() {
        let source = "[link text](https://example.test) tail";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let map = &before.inline_source_maps[0];
        let parts = ["one", "two"];
        let insertion =
            mapped_multiline_insert(source, map, 4, SourceAffinity::Downstream, &parts, true)
                .expect("link style maps to source delimiters");
        let splices = mapped_source_splices(
            source,
            map,
            4..4,
            &insertion.source_text,
            SourceAffinity::Downstream,
        )
        .expect("link insertion point maps");
        let applied = graphite_core::document_edits::apply_splices(source, &splices)
            .expect("multiline link paste applies");
        let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(after.inline_source_maps[0].visible_text, "linkone");
        assert_eq!(after.inline_source_maps[1].visible_text, "two text tail");
        assert!(mapped_style_range_preserved(
            map,
            &after.inline_source_maps[0],
            source,
            &applied.content,
            0..4,
            0,
        ));
        assert!(mapped_style_range_preserved(
            map,
            &after.inline_source_maps[1],
            source,
            &applied.content,
            4..map.visible_text.len(),
            3,
        ));
    }

    #[test]
    fn multiline_paste_collapses_blank_separator_lines() {
        assert_eq!(
            split_multiline_paste("first\r\n\r\nsecond\n"),
            vec!["first".to_owned(), "second".to_owned()]
        );
    }

    #[test]
    fn multiline_list_paste_uses_list_enter_splits_and_keeps_following_items() {
        for (source, first_caret, expected_prefix, expected_markers) in [
            ("- abTAIL\n- existing", 2, "- ", ["- ", "- "]),
            ("3. abTAIL\n4. existing", 2, "4. ", ["3. ", "4. "]),
            (
                "- [x] abTAIL\n- [ ] existing",
                2,
                "- [ ] ",
                ["- [x] ", "- [ ] "],
            ),
        ] {
            let before = parse_markdown_to_document_mapped(source, "test.md");
            let first_edits = mapped_source_splices(
                source,
                &before.inline_source_maps[0],
                first_caret..first_caret,
                "first",
                SourceAffinity::Downstream,
            )
            .expect("first list segment maps");
            let mut content = graphite_core::document_edits::apply_splices(source, &first_edits)
                .expect("first list segment applies")
                .content;
            let current = parse_markdown_to_document_mapped(&content, "test.md");
            let (split, suffix) = mapped_list_split_splice(
                &content,
                &current.inline_source_maps[0],
                7,
                SourceAffinity::Downstream,
            )
            .expect("list Enter split maps");
            assert_eq!(suffix, "TAIL");
            assert!(split.insert.contains(expected_prefix));
            content = graphite_core::document_edits::apply_splices(&content, &[split])
                .expect("list split applies")
                .content;
            let current = parse_markdown_to_document_mapped(&content, "test.md");
            let second_edits = mapped_source_splices(
                &content,
                &current.inline_source_maps[1],
                0..0,
                "second",
                SourceAffinity::Downstream,
            )
            .expect("second list segment maps");
            content = graphite_core::document_edits::apply_splices(&content, &second_edits)
                .expect("second list segment applies")
                .content;
            let after = parse_markdown_to_document_mapped(&content, "test.md");
            assert_eq!(after.inline_source_maps[0].visible_text, "abfirst");
            assert_eq!(after.inline_source_maps[1].visible_text, "secondTAIL");
            assert_eq!(after.inline_source_maps[2].visible_text, "existing");
            assert!(content.starts_with(expected_markers[0]));
            assert!(
                content
                    .lines()
                    .nth(1)
                    .is_some_and(|line| line.starts_with(expected_markers[1]))
            );
            if source.contains("[x]") {
                let Some(Block::List { items, .. }) = after.document.blocks.first() else {
                    panic!("task paste remains a list");
                };
                assert_eq!(items.len(), 3);
                assert_eq!(items[0].checked, Some(true));
                assert_eq!(items[1].checked, Some(false));
                assert_eq!(items[2].checked, Some(false));
            }
        }
    }

    #[test]
    fn inline_code_payload_maps_without_exposing_its_delimiters() {
        let source = "before `inline code` after";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        let leaf = &mapped.inline_source_maps[0];
        assert_eq!(leaf.visible_text, "before inline code after");
        let syntax = leaf
            .syntax
            .iter()
            .find(|span| span.mark == InlineMark::Code)
            .unwrap();
        assert_eq!(
            &source[syntax.opening.start.get()..syntax.opening.end.get()],
            "`"
        );
        assert_eq!(
            &source[syntax.closing.start.get()..syntax.closing.end.get()],
            "`"
        );
        let code: Vec<_> = leaf
            .segments
            .iter()
            .filter(|segment| segment.marks.contains(&syntax.id))
            .collect();
        let visible_range = code.first().unwrap().visible.start..code.last().unwrap().visible.end;
        let source_range =
            code.first().unwrap().source.start.get()..code.last().unwrap().source.end.get();
        assert_eq!(&leaf.visible_text[visible_range.clone()], "inline code");
        assert_eq!(&source[source_range], "inline code");
        assert!(leaf.is_valid_for(source));

        let edits = mapped_source_splices(
            source,
            leaf,
            visible_range,
            "edited code",
            SourceAffinity::Downstream,
        )
        .unwrap();
        let applied = graphite_core::document_edits::apply_splices(source, &edits).unwrap();
        assert_eq!(applied.content, "before `edited code` after");
        assert_eq!(
            parse_markdown_to_document_mapped(&applied.content, "test.md").inline_source_maps[0]
                .visible_text,
            "before edited code after"
        );

        let source = "`x`";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        let edits = mapped_source_splices(
            source,
            &mapped.inline_source_maps[0],
            1..1,
            "`",
            SourceAffinity::Downstream,
        )
        .unwrap();
        let applied = graphite_core::document_edits::apply_splices(source, &edits).unwrap();
        let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(after.inline_source_maps[0].visible_text, "x`");
        assert_eq!(
            after.inline_source_maps[0]
                .syntax
                .iter()
                .find(|span| span.mark == InlineMark::Code)
                .map(|span| &applied.content[span.opening.start.get()..span.opening.end.get()]),
            Some("``")
        );
    }

    #[test]
    fn paragraph_and_heading_split_candidates_keep_markdown_structure() {
        for (source, caret, insertion, expected_blocks, left, right) in [
            ("Hello world", 5, "\n\n", 2, "Hello", "world"),
            ("# Hello world\n", 5, "\n", 2, "Hello", "world"),
            ("**Hello world**", 5, "\n\n", 2, "Hello", "world"),
        ] {
            let before = parse_markdown_to_document_mapped(source, "test.md");
            let map = &before.inline_source_maps[0];
            let (splice, mapped_suffix) = crate::typeset::markdown::mapped_split_splice(
                source,
                map,
                caret,
                insertion,
                SourceAffinity::Downstream,
            )
            .expect("split maps to source");
            assert_eq!(mapped_suffix, right);
            let applied = graphite_core::document_edits::apply_splices(source, &[splice])
                .expect("split splice applies");
            let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
            assert_eq!(after.document.blocks.len(), expected_blocks);
            assert_eq!(after.inline_source_maps[0].visible_text, left);
            assert_eq!(after.inline_source_maps[1].visible_text, mapped_suffix);
            assert!(matches!(after.document.blocks[1], Block::Paragraph { .. }));
            if source.starts_with("**") {
                assert!(
                    after.inline_source_maps[0]
                        .syntax
                        .iter()
                        .any(|span| span.mark == InlineMark::Strong)
                );
                assert!(
                    after.inline_source_maps[1]
                        .syntax
                        .iter()
                        .any(|span| span.mark == InlineMark::Strong)
                );
            }
        }
    }

    #[test]
    fn list_enter_continues_bullet_ordered_and_task_markers() {
        for (source, expected_prefix, expected_items) in [
            ("- alpha", "- ", "- al\n- pha"),
            ("3. alpha", "4. ", "3. al\n4. pha"),
            ("- [x] alpha", "- [ ] ", "- [x] al\n- [ ] pha"),
        ] {
            let before = parse_markdown_to_document_mapped(source, "test.md");
            let map = &before.inline_source_maps[0];
            let (splice, suffix) = crate::typeset::markdown::mapped_list_split_splice(
                source,
                map,
                2,
                SourceAffinity::Downstream,
            )
            .expect("list split maps to source");
            assert!(splice.insert.contains(expected_prefix));
            assert_eq!(suffix, "pha");
            let applied = graphite_core::document_edits::apply_splices(source, &[splice])
                .expect("list split applies");
            assert_eq!(applied.content, expected_items);
            let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
            assert_eq!(after.inline_source_maps.len(), 2);
            assert_eq!(after.inline_source_maps[0].visible_text, "al");
            assert_eq!(after.inline_source_maps[1].visible_text, "pha");
            if source.contains("[x]") {
                let Some(Block::List { items, .. }) = after.document.blocks.first() else {
                    panic!("task split remains a list");
                };
                assert_eq!(items.len(), 2);
                assert_eq!(items[0].checked, Some(true));
                assert_eq!(items[1].checked, Some(false));
            }
        }
    }

    #[test]
    fn ordered_list_enter_creates_next_item_renumbers_siblings_and_allows_typing() {
        let source = "1. first\n2. second\n3. third";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let (splices, suffix) = crate::typeset::markdown::mapped_list_split_splices(
            source,
            &before.document.blocks,
            0,
            &before.inline_source_maps[0],
            before.inline_source_maps[0].visible_text.len(),
            SourceAffinity::Downstream,
        )
        .expect("ordered list split maps");
        assert!(suffix.is_empty());
        let applied = graphite_core::document_edits::apply_splices(source, &splices)
            .expect("ordered list split applies");
        assert_eq!(applied.content, "1. first\n2. \n3. second\n4. third");
        assert_eq!(
            graphite_core::document_edits::apply_splices(&applied.content, &applied.inverse)
                .expect("undo restores original")
                .content,
            source
        );

        let after_split = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(after_split.inline_source_maps.len(), 4);
        assert_eq!(after_split.inline_source_maps[1].visible_text, "");
        let type_edits = mapped_source_splices(
            &applied.content,
            &after_split.inline_source_maps[1],
            0..0,
            "added",
            SourceAffinity::Downstream,
        )
        .expect("typing into newly created numbered item maps");
        let typed = graphite_core::document_edits::apply_splices(&applied.content, &type_edits)
            .expect("typing into newly created numbered item applies");
        assert_eq!(typed.content, "1. first\n2. added\n3. second\n4. third");

        // Splitting at the end or start of a formatted item stays outside delimiters.
        let formatted = "1. **first**";
        let parsed_fmt = parse_markdown_to_document_mapped(formatted, "test.md");
        let (end_splices, _) = crate::typeset::markdown::mapped_list_split_splices(
            formatted,
            &parsed_fmt.document.blocks,
            0,
            &parsed_fmt.inline_source_maps[0],
            parsed_fmt.inline_source_maps[0].visible_text.len(),
            SourceAffinity::Upstream,
        )
        .expect("end split on bold list item maps");
        assert_eq!(
            graphite_core::document_edits::apply_splices(formatted, &end_splices)
                .expect("end split applies")
                .content,
            "1. **first**\n2. "
        );
        let (start_splices, start_suffix) = crate::typeset::markdown::mapped_list_split_splices(
            formatted,
            &parsed_fmt.document.blocks,
            0,
            &parsed_fmt.inline_source_maps[0],
            0,
            SourceAffinity::Downstream,
        )
        .expect("start split on bold list item maps");
        assert_eq!(start_suffix, "first");
        assert_eq!(
            graphite_core::document_edits::apply_splices(formatted, &start_splices)
                .expect("start split applies")
                .content,
            "1. \n2. **first**"
        );

        // Preserves ')' punctuation and keeps outer numbering intact for nested lists.
        let paren = "4) first\n5) second";
        let parsed_paren = parse_markdown_to_document_mapped(paren, "test.md");
        let (paren_splices, _) = crate::typeset::markdown::mapped_list_split_splices(
            paren,
            &parsed_paren.document.blocks,
            0,
            &parsed_paren.inline_source_maps[0],
            parsed_paren.inline_source_maps[0].visible_text.len(),
            SourceAffinity::Downstream,
        )
        .expect("paren ordered list split maps");
        assert_eq!(
            graphite_core::document_edits::apply_splices(paren, &paren_splices)
                .expect("paren split applies")
                .content,
            "4) first\n5) \n6) second"
        );

        let nested = "1. outer\n   1. inner1\n   2. inner2\n2. outer2";
        let parsed_nested = parse_markdown_to_document_mapped(nested, "test.md");
        let inner1 = parsed_nested
            .inline_source_maps
            .iter()
            .find(|map| map.visible_text == "inner1")
            .expect("inner1 map exists");
        let (nested_splices, _) = crate::typeset::markdown::mapped_list_split_splices(
            nested,
            &parsed_nested.document.blocks,
            0,
            inner1,
            inner1.visible_text.len(),
            SourceAffinity::Downstream,
        )
        .expect("nested ordered list split maps");
        assert_eq!(
            graphite_core::document_edits::apply_splices(nested, &nested_splices)
                .expect("nested split applies")
                .content,
            "1. outer\n   1. inner1\n   2. \n   3. inner2\n2. outer2"
        );
    }

    #[test]
    fn list_backspace_joins_item_with_previous_and_keeps_list_formatting() {
        // Ordered list join renumbers following siblings and round-trips undo.
        let source = "1. first\n2. second\n3. third";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let joined_result = crate::typeset::markdown::join_adjacent_list_items(
            source,
            "test.md",
            &before.document.blocks,
            &before.inline_source_maps[0],
            &before.inline_source_maps[1],
        )
        .expect("adjacent ordered list items join");
        assert!(!joined_result.inserted_space);
        assert_eq!(joined_result.affected, 0..1);
        assert_eq!(joined_result.content, "1. firstsecond\n2. third");
        assert_eq!(joined_result.parsed.inline_source_maps.len(), 2);
        assert_eq!(
            joined_result.parsed.inline_source_maps[0].visible_text,
            "firstsecond"
        );
        assert_eq!(
            joined_result.parsed.inline_source_maps[1].visible_text,
            "third"
        );
        let applied = graphite_core::document_edits::apply_splices(source, &joined_result.splices)
            .expect("join splices apply");
        assert_eq!(applied.content, joined_result.content);
        assert_eq!(
            graphite_core::document_edits::apply_splices(&applied.content, &applied.inverse)
                .expect("undo restores original list")
                .content,
            source
        );

        // Joining an empty item removes it and renumbers following items.
        let with_empty = "1. first\n2. \n3. third";
        let parsed_empty = parse_markdown_to_document_mapped(with_empty, "test.md");
        let joined_empty = crate::typeset::markdown::join_adjacent_list_items(
            with_empty,
            "test.md",
            &parsed_empty.document.blocks,
            &parsed_empty.inline_source_maps[0],
            &parsed_empty.inline_source_maps[1],
        )
        .expect("empty numbered item joins cleanly");
        assert!(!joined_empty.inserted_space);
        assert_eq!(joined_empty.content, "1. first\n2. third");

        // Joining into an empty first item keeps the first marker intact.
        let empty_first = "1. \n2. second";
        let parsed_empty_first = parse_markdown_to_document_mapped(empty_first, "test.md");
        let joined_empty_first = crate::typeset::markdown::join_adjacent_list_items(
            empty_first,
            "test.md",
            &parsed_empty_first.document.blocks,
            &parsed_empty_first.inline_source_maps[0],
            &parsed_empty_first.inline_source_maps[1],
        )
        .expect("joining into empty first item keeps marker");
        assert_eq!(joined_empty_first.content, "1. second");

        // Joining adjacent bold items preserves both bold spans and list formatting.
        let bold_items = "1. **first**\n2. **second**";
        let parsed_bold = parse_markdown_to_document_mapped(bold_items, "test.md");
        let joined_bold = crate::typeset::markdown::join_adjacent_list_items(
            bold_items,
            "test.md",
            &parsed_bold.document.blocks,
            &parsed_bold.inline_source_maps[0],
            &parsed_bold.inline_source_maps[1],
        )
        .expect("bold list items join without dropping marks");
        assert!(joined_bold.content.starts_with("1. **first**"));
        assert!(joined_bold.content.ends_with("**second**"));
        assert_eq!(joined_bold.parsed.inline_source_maps.len(), 1);
        assert_eq!(joined_bold.parsed.inline_source_maps[0].syntax.len(), 2);

        // Bullet and task lists keep their formatting too.
        for (input, expected) in [
            ("- first\n- second", "- firstsecond"),
            ("- [x] first\n- [ ] second", "- [x] firstsecond"),
        ] {
            let parsed_input = parse_markdown_to_document_mapped(input, "test.md");
            let joined_input = crate::typeset::markdown::join_adjacent_list_items(
                input,
                "test.md",
                &parsed_input.document.blocks,
                &parsed_input.inline_source_maps[0],
                &parsed_input.inline_source_maps[1],
            )
            .expect("bullet/task list items join");
            assert_eq!(joined_input.content, expected);
        }

        // Items at different nesting depths do not join.
        let nested = "1. outer\n   1. inner";
        let parsed_nested = parse_markdown_to_document_mapped(nested, "test.md");
        assert!(
            crate::typeset::markdown::join_adjacent_list_items(
                nested,
                "test.md",
                &parsed_nested.document.blocks,
                &parsed_nested.inline_source_maps[0],
                &parsed_nested.inline_source_maps[1],
            )
            .is_none()
        );
    }

    #[test]
    fn typing_into_empty_heading_and_blockquote_maps_cleanly() {
        for (source, insert, expected_source, expected_visible) in [
            ("# ", "Title", "# Title", "Title"),
            ("## ", "Sub", "## Sub", "Sub"),
            ("# \n", "Title", "# Title\n", "Title"),
            ("> ", "Note", "> Note", "Note"),
        ] {
            let parsed = parse_markdown_to_document_mapped(source, "test.md");
            let map = &parsed.inline_source_maps[0];
            assert!(map.visible_text.is_empty());
            let edits =
                mapped_source_splices(source, map, 0..0, insert, SourceAffinity::Downstream)
                    .expect("typing into empty heading/quote maps");
            let applied =
                graphite_core::document_edits::apply_splices(source, &edits).expect("edit applies");
            assert_eq!(applied.content, expected_source);
            let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
            assert_eq!(after.inline_source_maps[0].visible_text, expected_visible);
            if source.starts_with('#') {
                assert!(matches!(
                    after.document.blocks.first(),
                    Some(Block::Heading { .. })
                ));
            } else {
                assert!(matches!(
                    after.document.blocks.first(),
                    Some(Block::BlockQuote { .. })
                ));
            }
        }
    }

    #[test]
    fn virtual_blank_lines_track_repeated_enters_everywhere() {
        for (source, expected_offsets) in [
            ("", vec![0]),
            ("\n", vec![0, 1]),
            ("\n\n", vec![0, 1, 2]),
            ("hello\n", vec![6]),
            ("hello\n\n", vec![7]),
            ("hello\n\n\n", vec![7, 8]),
            ("hello\n\n\n\n", vec![7, 8, 9]),
            ("hello\n\nworld", vec![]),
            ("hello\n\n\nworld", vec![7]),
            ("hello\n\n\n\nworld", vec![7, 8]),
            ("# Title\n\n", vec![9]),
            ("# Title\n\n\n", vec![9, 10]),
        ] {
            let mut parsed = parse_markdown_to_document_mapped(source, "test.md");
            let offsets = crate::typeset::markdown::virtual_blank_line_offsets(
                source,
                &parsed.document.blocks,
            );
            assert_eq!(offsets, expected_offsets, "source={source:?}");
            let base_blocks = parsed.document.blocks.len();
            let base_leaves = parsed.inline_source_maps.len();
            crate::typeset::markdown::inject_virtual_blank_leaves(
                source,
                &parsed.document.blocks,
                &mut parsed.inline_source_maps,
            );
            crate::typeset::markdown::inject_virtual_blank_blocks(source, &mut parsed.document);
            assert_eq!(
                parsed.document.blocks.len(),
                base_blocks + expected_offsets.len(),
                "blocks for {source:?}"
            );
            assert_eq!(
                parsed.inline_source_maps.len(),
                base_leaves + expected_offsets.len(),
                "leaves for {source:?}"
            );
        }
    }

    #[test]
    fn enter_on_empty_list_item_exits_or_outdents_one_level() {
        for (source, expected, outdented) in [
            ("- ", "", false),
            ("- [ ] ", "", false),
            ("- parent\n  - ", "- parent\n- ", true),
        ] {
            let before = parse_markdown_to_document_mapped(source, "test.md");
            let empty_index = before
                .inline_source_maps
                .iter()
                .position(|map| map.visible_text.is_empty())
                .expect("empty list item gets a virtual source map");
            assert_eq!(
                source
                    .get(before.inline_source_maps[empty_index].leaf_source_range())
                    .unwrap_or_default()
                    .trim(),
                if outdented {
                    "-"
                } else if source.contains("[ ]") {
                    "- [ ]"
                } else {
                    "-"
                }
            );
            let Ok(Some((splice, did_outdent))) =
                crate::typeset::markdown::mapped_empty_list_enter_splice(
                    source,
                    &before.inline_source_maps[empty_index],
                )
            else {
                panic!(
                    "empty list map failed: {source:?} {:#?}",
                    before.inline_source_maps
                );
            };
            assert_eq!(did_outdent, outdented);
            let applied = graphite_core::document_edits::apply_splices(source, &[splice])
                .expect("empty item edit applies atomically");
            assert_eq!(applied.content, expected);
            if outdented {
                let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
                let Some(Block::List { items, .. }) = after.document.blocks.first() else {
                    panic!("outdented item remains a list");
                };
                assert_eq!(
                    items.iter().map(|item| item.depth).collect::<Vec<_>>(),
                    [0, 0]
                );
            }
        }
    }

    #[test]
    fn mapped_list_indent_splice_preserves_items_and_round_trips_depth() {
        let source = "- first\n- second";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let splice = crate::typeset::markdown::mapped_list_indent_splice(
            source,
            &before.inline_source_maps[1],
            true,
        )
        .expect("nested item has an exact line prefix");
        let nested =
            graphite_core::document_edits::apply_splices(source, std::slice::from_ref(&splice))
                .expect("indent splice applies")
                .content;
        assert_eq!(nested, "- first\n  - second");
        let mut after = parse_markdown_to_document_mapped(&nested, "test.md");
        assert!(crate::typeset::markdown::reconcile_inline_source_maps(
            &before.inline_source_maps,
            &mut after.inline_source_maps,
            &splice,
        ));
        let Some(Block::List { items, .. }) = after.document.blocks.first() else {
            panic!("indent remains a list");
        };
        assert_eq!(
            items.iter().map(|item| item.depth).collect::<Vec<_>>(),
            [0, 1]
        );
        assert_eq!(
            after
                .inline_source_maps
                .iter()
                .map(|map| map.visible_text.as_str())
                .collect::<Vec<_>>(),
            ["first", "second"]
        );

        let splice = crate::typeset::markdown::mapped_list_indent_splice(
            &nested,
            &after.inline_source_maps[1],
            false,
        )
        .expect("nested item outdents safely");
        let restored = graphite_core::document_edits::apply_splices(&nested, &[splice])
            .expect("outdent splice applies")
            .content;
        assert_eq!(restored, source);
    }

    #[test]
    fn plain_paragraph_join_removes_only_the_blank_line_gap() {
        let source = "First\n\nSecond";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        assert_eq!(before.inline_source_maps.len(), 2);
        let splice = crate::typeset::markdown::mapped_paragraph_join_splice(
            source,
            &before.inline_source_maps[0],
            &before.inline_source_maps[1],
        )
        .expect("paragraph leaves join safely");
        let applied = graphite_core::document_edits::apply_splices(source, &[splice])
            .expect("join splice applies");
        let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(after.document.blocks.len(), 1);
        assert_eq!(after.inline_source_maps.len(), 1);
        assert_eq!(after.inline_source_maps[0].visible_text, "First Second");
        assert_eq!(applied.content, "First\nSecond");
    }

    #[test]
    fn formatted_paragraph_join_preserves_both_mark_ranges() {
        let source = "**First**\n\n**Second**";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let splice = crate::typeset::markdown::mapped_paragraph_join_splice(
            source,
            &before.inline_source_maps[0],
            &before.inline_source_maps[1],
        )
        .expect("formatted paragraphs join safely");
        let applied = graphite_core::document_edits::apply_splices(source, &[splice])
            .expect("join splice applies");
        let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(after.document.blocks.len(), 1);
        assert_eq!(after.inline_source_maps[0].visible_text, "First Second");
        assert_eq!(after.inline_source_maps[0].syntax.len(), 2);
        assert!(
            after.inline_source_maps[0]
                .syntax
                .iter()
                .all(|span| span.mark == InlineMark::Strong)
        );
    }

    #[test]
    fn boundary_join_preserves_callouts_and_stays_inside_their_paragraphs() {
        use crate::typeset::markdown::join_adjacent_paragraphs;
        for (source, expected) in [
            ("> First\n>\n> Second\n", "> First Second\n"),
            (
                "> [!TIP]\n> **First**\n>\n> _Second_\n",
                "> [!TIP]\n> **First** _Second_\n",
            ),
            ("> > First\n> >\n> > Second", "> > First Second"),
        ] {
            let before = parse_markdown_to_document_mapped(source, "test.md");
            let [left, right] = before.inline_source_maps.as_slice() else {
                panic!("expected two paragraph leaves");
            };
            let (_, joined, after, affected) =
                join_adjacent_paragraphs(source, "test.md", &before.document.blocks, left, right)
                    .expect("adjacent paragraphs in the same quote");
            assert_eq!(joined, expected);
            assert_eq!(affected, 0..1);
            assert_eq!(after.inline_source_maps[0].visible_text, "First Second");
        }
    }

    #[test]
    fn boundary_join_leaves_tables_and_separate_containers_intact() {
        use crate::typeset::markdown::join_adjacent_paragraphs;
        for source in ["Outside\n\n> Quoted", "| A | B |\n| --- | --- |\n| C | D |"] {
            let before = parse_markdown_to_document_mapped(source, "test.md");
            assert!(
                join_adjacent_paragraphs(
                    source,
                    "test.md",
                    &before.document.blocks,
                    &before.inline_source_maps[0],
                    &before.inline_source_maps[1],
                )
                .is_none()
            );
        }
    }

    #[test]
    fn hard_break_inserts_a_visible_line_break_without_splitting_the_paragraph() {
        let source = "Hello world";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let (splice, suffix) = crate::typeset::markdown::mapped_split_splice(
            source,
            &before.inline_source_maps[0],
            5,
            "  \n",
            SourceAffinity::Downstream,
        )
        .expect("hard break maps to source");
        let applied = graphite_core::document_edits::apply_splices(source, &[splice])
            .expect("hard break applies");
        let after = parse_markdown_to_document_mapped(&applied.content, "test.md");
        assert_eq!(after.document.blocks.len(), 1);
        assert_eq!(after.inline_source_maps.len(), 1);
        assert_eq!(after.inline_source_maps[0].visible_text, "Hello\nworld");
        assert_eq!(suffix, "world");
    }

    #[test]
    fn mapped_parse_separates_link_label_from_destination_and_title() {
        let source = "Read [label](guide.md#start \"Guide\") now";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        let leaf = mapped.inline_source_maps.first().unwrap();
        assert_eq!(leaf.visible_text, "Read label now");
        let link = leaf
            .syntax
            .iter()
            .find(|span| span.mark == InlineMark::Link)
            .unwrap();
        assert_eq!(
            &source[link.opening.start.get()..link.opening.end.get()],
            "["
        );
        assert_eq!(
            &source[link.closing.start.get()..link.closing.end.get()],
            "](guide.md#start \"Guide\")"
        );
        assert_eq!(
            link.destination
                .as_ref()
                .map(|range| &source[range.start.get()..range.end.get()]),
            Some("guide.md#start")
        );
        let link_id = link.id;
        let label = leaf
            .segments
            .iter()
            .filter(|segment| segment.marks.contains(&link_id))
            .collect::<Vec<_>>();
        assert_eq!(
            &source
                [label.first().unwrap().source.start.get()..label.last().unwrap().source.end.get()],
            "label"
        );

        let reference = "Read [label][guide].\n\n[guide]: guide.md";
        let mapped = parse_markdown_to_document_mapped(reference, "test.md");
        let link = mapped.inline_source_maps[0]
            .syntax
            .iter()
            .find(|span| span.mark == InlineMark::Link)
            .unwrap();
        assert!(link.destination.is_none());
    }

    #[test]
    fn mapped_table_cells_keep_row_major_leaf_source_ranges() {
        let source = "| Name | Value |\n| --- | --- |\n| A | 1 |\n| B | 2 |";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        let [Block::Table { headers, rows, .. }] = mapped.document.blocks.as_slice() else {
            panic!("table parses");
        };
        let cells: Vec<_> = headers
            .iter()
            .chain(rows.iter().flat_map(|row| row.iter()))
            .collect();
        assert_eq!(mapped.inline_source_maps.len(), cells.len());
        for (map, cell) in mapped.inline_source_maps.iter().zip(cells) {
            assert_eq!(map.leaf_source_range(), cell.source_range);
            assert!(map.is_valid_for(source));
        }
        assert_eq!(
            mapped
                .inline_source_maps
                .iter()
                .map(|map| map.visible_text.as_str())
                .collect::<Vec<_>>(),
            ["Name", "Value", "A", "1", "B", "2"]
        );
    }

    #[test]
    fn rectangular_table_paste_patches_cells_atomically_and_escapes_pipes() {
        let source = "| Name | Value |\n| --- | --- |\n| A | 1 |\n| B | 2 |";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        let values = ["A | X", "10", "B", "20"];
        let edits = mapped.inline_source_maps[2..]
            .iter()
            .zip(values)
            .flat_map(|(cell, value)| {
                mapped_source_splices(
                    source,
                    cell,
                    0..cell.visible_text.len(),
                    if value == "A | X" {
                        "A&#32;&#124;&#32;X"
                    } else {
                        value
                    },
                    SourceAffinity::Downstream,
                )
                .expect("cell maps to safe source edits")
            })
            .collect::<Vec<_>>();
        let pasted = graphite_core::document_edits::apply_splices(source, &edits)
            .expect("rectangular edits apply atomically")
            .content;
        let reparsed = parse_markdown_to_document_mapped(&pasted, "test.md");
        assert_eq!(
            reparsed.inline_source_maps[2..]
                .iter()
                .map(|cell| cell.visible_text.as_str())
                .collect::<Vec<_>>(),
            values
        );
        assert!(pasted.contains("A&#32;&#124;&#32;X"));
        let Block::Table { headers, rows, .. } = &reparsed.document.blocks[0] else {
            panic!("table structure retained");
        };
        assert_eq!(headers.len(), 2);
        assert_eq!(rows.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2]);
    }

    #[test]
    fn mapped_format_toggle_wraps_and_unwraps_selected_source_only() {
        let source = "Keep label destination";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        let selection = 5..10;
        let edits = crate::typeset::markdown::mapped_toggle_mark_splices(
            source,
            &before.inline_source_maps[0],
            selection.clone(),
            InlineMark::Strong,
            SourceAffinity::Downstream,
        )
        .expect("selected text wraps");
        let wrapped = graphite_core::document_edits::apply_splices(source, &edits)
            .expect("format splice applies")
            .content;
        assert_eq!(wrapped, "Keep **label** destination");
        let after = parse_markdown_to_document_mapped(&wrapped, "test.md");
        assert_eq!(after.inline_source_maps[0].visible_text, source);
        assert!(crate::typeset::markdown::mapped_format_matches(
            source,
            &wrapped,
            &before.inline_source_maps[0],
            &after.inline_source_maps[0],
            selection.clone(),
            InlineMark::Strong,
            true,
        ));
        let edits = crate::typeset::markdown::mapped_toggle_mark_splices(
            &wrapped,
            &after.inline_source_maps[0],
            selection.clone(),
            InlineMark::Strong,
            SourceAffinity::Downstream,
        )
        .expect("whole marked range unwraps");
        let unwrapped = graphite_core::document_edits::apply_splices(&wrapped, &edits)
            .expect("unwrap splice applies")
            .content;
        assert_eq!(unwrapped, source);
        let after_unwrap = parse_markdown_to_document_mapped(&unwrapped, "test.md");
        assert!(crate::typeset::markdown::mapped_format_matches(
            &wrapped,
            &unwrapped,
            &after.inline_source_maps[0],
            &after_unwrap.inline_source_maps[0],
            selection,
            InlineMark::Strong,
            false,
        ));
    }

    #[test]
    fn mapped_format_toggle_preserves_link_destination_and_rejects_partial_unwrap() {
        let source = "[label](guide.md#section \"Title\")";
        let before = parse_markdown_to_document_mapped(source, "test.md");
        assert_eq!(before.inline_source_maps[0].visible_text, "label");
        assert_eq!(
            before.inline_source_maps[0]
                .source_at_visible(VisibleByte::new(0), SourceAffinity::Downstream)
                .map(|source| source.get()),
            Some(1)
        );
        let edits = crate::typeset::markdown::mapped_toggle_mark_splices(
            source,
            &before.inline_source_maps[0],
            0..5,
            InlineMark::Emphasis,
            SourceAffinity::Downstream,
        )
        .expect("link label can be formatted");
        let formatted = graphite_core::document_edits::apply_splices(source, &edits)
            .expect("format splice applies")
            .content;
        assert_eq!(formatted, "[*label*](guide.md#section \"Title\")");
        let after = parse_markdown_to_document_mapped(&formatted, "test.md");
        assert_eq!(after.inline_source_maps[0].visible_text, "label");
        assert!(crate::typeset::markdown::mapped_format_matches(
            source,
            &formatted,
            &before.inline_source_maps[0],
            &after.inline_source_maps[0],
            0..5,
            InlineMark::Emphasis,
            true,
        ));

        let bold = "**abcdef**";
        let bold_map = parse_markdown_to_document_mapped(bold, "test.md");
        let edits = crate::typeset::markdown::mapped_toggle_mark_splices(
            bold,
            &bold_map.inline_source_maps[0],
            2..4,
            InlineMark::Strong,
            SourceAffinity::Downstream,
        )
        .expect("partial selection can remove formatting");
        let unformatted = graphite_core::document_edits::apply_splices(bold, &edits)
            .expect("partial unformat applies")
            .content;
        assert_eq!(unformatted, "**ab**cd**ef**");
        let after_partial = parse_markdown_to_document_mapped(&unformatted, "test.md");
        assert_eq!(after_partial.inline_source_maps[0].visible_text, "abcdef");
        assert!(crate::typeset::markdown::mapped_format_matches(
            bold,
            &unformatted,
            &bold_map.inline_source_maps[0],
            &after_partial.inline_source_maps[0],
            2..4,
            InlineMark::Strong,
            false,
        ));
        for (range, expected) in [(0..2, "ab**cdef**"), (4..6, "**abcd**ef")] {
            let edits = crate::typeset::markdown::mapped_toggle_mark_splices(
                bold,
                &bold_map.inline_source_maps[0],
                range,
                InlineMark::Strong,
                SourceAffinity::Downstream,
            )
            .expect("edge selection can remove formatting");
            let result = graphite_core::document_edits::apply_splices(bold, &edits)
                .expect("edge unformat applies")
                .content;
            assert_eq!(result, expected);
        }
    }

    #[test]
    fn mapped_parse_keeps_decoded_spans_atomic_and_offsets_absolute() {
        let source = "---\ntitle: Mapped\n---\n# A &amp; B\n\n- one\n- **two**";
        let mapped = parse_markdown_to_document_mapped(source, "fallback");
        assert!(mapped.inline_source_maps.iter().any(|leaf| {
            leaf.visible_text == "A & B"
                && leaf.segments.iter().any(|segment| {
                    segment.kind == InlineSourceKind::Decoded
                        && source[segment.source.start.get()..segment.source.end.get()]
                            .contains("&amp;")
                })
        }));
        assert!(mapped.inline_source_maps.iter().any(|leaf| {
            leaf.visible_text == "two"
                && leaf.leaf_source.start.get() >= source.find("- **two**").unwrap()
        }));
        for leaf in mapped.inline_source_maps {
            assert!(leaf.segments.iter().all(|segment| {
                segment.source.start <= segment.source.end
                    && source
                        .get(segment.source.start.get()..segment.source.end.get())
                        .is_some()
                    && leaf.visible_text.get(segment.visible.clone()).is_some()
            }));
        }
    }

    #[test]
    fn mapped_parse_reconciles_callout_prefix_and_soft_break_projection() {
        let source = "> [!NOTE] Intro\n> continued";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        assert!(
            mapped.inline_source_maps.iter().any(|leaf| {
                leaf.visible_text == "Intro continued" && leaf.is_valid_for(source)
            })
        );
    }

    #[test]
    fn edits_quote_lines_callout_body_and_empty_table_cells() {
        use crate::typeset::markdown::mapped_replacement_matches;
        for (source, value, selected, insert) in [
            ("> first\n> second", "first second", 5..6, ""),
            ("> [!TIP]\n> **Keep** going", "Keep going", 4..4, "!"),
            ("| A | B |\n| --- | --- |\n|   | c |", "", 0..0, "x"),
        ] {
            use crate::typeset::document_model::SourceAffinity;
            let mapped = parse_markdown_to_document_mapped(source, "test.md");
            let index = mapped
                .inline_source_maps
                .iter()
                .position(|map| map.visible_text == value)
                .unwrap();
            let map = &mapped.inline_source_maps[index];
            let edits = mapped_source_splices(
                source,
                map,
                selected.clone(),
                insert,
                SourceAffinity::Downstream,
            )
            .unwrap();
            let edited = graphite_core::document_edits::apply_splices(source, &edits)
                .unwrap()
                .content;
            let updated = parse_markdown_to_document_mapped(&edited, "test.md");
            assert!(
                mapped_replacement_matches(
                    source,
                    &edited,
                    map,
                    &updated.inline_source_maps[index],
                    selected,
                    insert,
                    SourceAffinity::Downstream
                ),
                "{edited:?}"
            );
        }
    }

    #[test]
    fn mapped_parse_tracks_editable_math_and_fenced_code_payload() {
        let source = "Math \\(x + 1\\) here.\n\n```rust\nlet value = 1;\n```";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        assert!(mapped.inline_source_maps.iter().any(|leaf| {
            leaf.visible_text == "Math \u{fffc} here."
                && leaf
                    .segments
                    .iter()
                    .any(|segment| segment.kind == InlineSourceKind::Math)
        }));
        assert!(mapped.inline_source_maps.iter().any(|leaf| {
            leaf.visible_text == "let value = 1;\n"
                && source[leaf.leaf_source_range()].starts_with("```rust")
        }));
    }

    #[test]
    fn mapped_prose_around_inline_math_edits_without_opening_the_math_object() {
        let source = "Before \\(x + 1\\) after.";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        let map = mapped
            .inline_source_maps
            .iter()
            .find(|map| map.visible_text == "Before \u{fffc} after.")
            .expect("inline math projection");
        let after = map.visible_text.find("after").unwrap();
        let edits = mapped_source_splices(
            source,
            map,
            after..after,
            "edited ",
            SourceAffinity::Downstream,
        )
        .expect("neighboring prose remains source-mapped");
        let applied = graphite_core::document_edits::apply_splices(source, &edits)
            .expect("mapped text insertion applies");
        assert_eq!(applied.content, "Before \\(x + 1\\) edited after.");

        let object = map
            .segments
            .iter()
            .find(|segment| segment.kind == InlineSourceKind::Math)
            .unwrap();
        assert!(matches!(
            mapped_source_splices(
                source,
                map,
                object.visible.clone(),
                "replacement",
                SourceAffinity::Downstream,
            ),
            Err(crate::typeset::markdown::MappedEditError::ObjectIsAtomic)
        ));
    }

    #[test]
    fn inserting_emoji_inside_bold_list_text_preserves_structure() {
        let source = "# Heading\n\n- prefix **boldword** and [link](https://example.com \"link title\") tail\n";
        let before = parse_markdown_to_document_mapped(source, "fixture.mdx");
        let (map_index, map) = before
            .inline_source_maps
            .iter()
            .enumerate()
            .find(|(_, map)| map.visible_text.contains("boldword"))
            .expect("mapped list paragraph");
        let bold = map.visible_text.find("boldword").unwrap();
        let visible = bold + 2..bold + 2;
        let edits = mapped_source_splices(
            source,
            map,
            visible.clone(),
            "🧪",
            SourceAffinity::Downstream,
        )
        .expect("emoji maps inside the bold span");
        let applied = graphite_core::document_edits::apply_splices(source, &edits)
            .expect("source transaction applies");
        let expected_visible = format!(
            "{}🧪{}",
            &map.visible_text[..visible.start],
            &map.visible_text[visible.end..]
        );
        let block_index = before
            .document
            .blocks
            .iter()
            .position(|block| block.source_range().contains(&map.leaf_source.start.get()))
            .expect("paragraph block");
        let _local = reparse_local_paragraph(
            source,
            &applied.content,
            "fixture.mdx",
            before.clone(),
            block_index,
            map_index,
            &edits[0],
            &expected_visible,
        );
        let reference = parse_markdown_to_document_mapped(&applied.content, "fixture.mdx");
        assert!(
            crate::typeset::markdown::mapped_replacement_matches(
                source,
                &applied.content,
                map,
                &reference.inline_source_maps[map_index],
                visible,
                "🧪",
                SourceAffinity::Downstream,
            ),
            "replacement validation failed: before={map:#?}, after={:#?}, source={:?}",
            reference.inline_source_maps[map_index],
            applied.content
        );
    }

    #[test]
    fn mapped_images_are_atomic_objects_and_preserve_neighboring_prose() {
        for source in [
            "Before ![alt text](image.png) after.",
            "Before ![](image.png) after.",
        ] {
            let mapped = parse_markdown_to_document_mapped(source, "test.md");
            let map = mapped
                .inline_source_maps
                .iter()
                .find(|map| map.visible_text == "Before \u{fffc} after.")
                .expect("image is represented by one atomic marker");
            assert!(map.segments.iter().any(|segment| {
                segment.kind == InlineSourceKind::Object
                    && &source[segment.source.start.get()..segment.source.end.get()]
                        == if source.contains("alt text") {
                            "![alt text](image.png)"
                        } else {
                            "![](image.png)"
                        }
            }));
        }
    }

    #[test]
    fn mapped_parse_preserves_frontmatter_html_footnotes_empty_cells_and_duplicate_slugs() {
        let source = concat!(
            "---\ntitle: Mapped fixture\ncustom: keep-me\n---\n",
            "# Repeat\n\n# Repeat\n\n",
            "| first | |\n| --- | --- |\n| value | |\n\n",
            "<div data-keep=\"yes\">inert</div>\n\n",
            "Text with a note[^n].\n\n[^n]: footnote body\n",
        );
        let mapped = parse_markdown_to_document_mapped(source, "fixture.md");
        assert!(mapped.document.frontmatter.is_some());
        assert_eq!(mapped.document.outline[0].slug, "repeat");
        assert_eq!(mapped.document.outline[1].slug, "repeat-1");
        assert!(mapped.document.footnotes.contains_key("n"));
        assert!(
            mapped
                .document
                .blocks
                .iter()
                .any(|block| matches!(block, Block::InertHtml { .. }))
        );
        assert!(
            mapped
                .inline_source_maps
                .iter()
                .all(|map| map.is_valid_for(source))
        );
        assert!(mapped.inline_source_maps.iter().any(|map| {
            map.visible_text == ""
                && source
                    .get(map.leaf_source_range())
                    .is_some_and(|raw| raw.trim().is_empty())
        }));
        assert!(mapped.inline_source_maps.iter().any(|map| {
            map.visible_text.contains("Text with a note")
                && map
                    .segments
                    .iter()
                    .any(|segment| segment.kind == InlineSourceKind::Object)
        }));

        let heading_map = mapped
            .inline_source_maps
            .iter()
            .find(|map| map.visible_text == "Repeat")
            .expect("mapped heading");
        let edit = mapped_source_splices(
            source,
            heading_map,
            0..0,
            "New ",
            SourceAffinity::Downstream,
        )
        .expect("heading insertion maps");
        let changed = graphite_core::document_edits::apply_splices(source, &edit)
            .expect("heading insertion applies");
        assert!(
            changed
                .content
                .starts_with("---\ntitle: Mapped fixture\ncustom: keep-me\n---\n")
        );
        assert!(
            changed
                .content
                .contains("<div data-keep=\"yes\">inert</div>")
        );
        let reparsed = parse_markdown_to_document_mapped(&changed.content, "fixture.md");
        assert_eq!(reparsed.document.outline[0].slug, "new-repeat");
        assert_eq!(reparsed.document.outline[1].slug, "repeat");
    }

    #[test]
    fn mapped_unicode_offsets_stay_on_utf8_boundaries() {
        let source = "Repeat repeat 👨‍👩‍👧‍👦 e\u{301} العربية mixed";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        let leaf = mapped.inline_source_maps.first().unwrap();
        assert_eq!(leaf.visible_text, source);
        assert!(leaf.is_valid_for(source));
        let emoji = leaf.visible_text.find('👨').unwrap();
        assert_eq!(
            leaf.source_at_visible(VisibleByte::new(emoji + 1), SourceAffinity::Downstream),
            None,
            "a visible byte inside a UTF-8 scalar is not an editable boundary"
        );
        for (offset, _) in leaf.visible_text.char_indices() {
            let source_offset = leaf
                .source_at_visible(VisibleByte::new(offset), SourceAffinity::Downstream)
                .unwrap()
                .get();
            assert!(source.is_char_boundary(source_offset));
        }
        assert_eq!(
            leaf.source_at_visible(
                VisibleByte::new(leaf.visible_text.len()),
                SourceAffinity::Upstream
            )
            .map(|source| source.get()),
            Some(source.len())
        );
    }

    #[test]
    fn mapped_splices_preserve_partial_marks_and_remove_empty_wrappers() {
        let source = "A **bold** Z";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        let map = &mapped.inline_source_maps[0];
        let partial =
            mapped_source_splices(source, map, 3..5, "X", SourceAffinity::Downstream).unwrap();
        assert_eq!(
            graphite_core::document_edits::apply_splices(source, &partial)
                .unwrap()
                .content,
            "A **bXd** Z"
        );
        let whole =
            mapped_source_splices(source, map, 2..6, "fresh", SourceAffinity::Downstream).unwrap();
        assert_eq!(
            graphite_core::document_edits::apply_splices(source, &whole)
                .unwrap()
                .content,
            "A fresh Z"
        );
    }

    #[test]
    fn mapped_splices_keep_nested_mark_wrappers_independent() {
        let source = "**outer *inner* end**";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        let map = &mapped.inline_source_maps[0];
        let edits =
            mapped_source_splices(source, map, 6..11, "core", SourceAffinity::Downstream).unwrap();
        let changed = graphite_core::document_edits::apply_splices(source, &edits)
            .unwrap()
            .content;
        assert_eq!(changed, "**outer core end**");
    }

    #[test]
    fn mapped_insertions_follow_style_boundary_affinity() {
        let source = "A **bold** Z";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        let map = &mapped.inline_source_maps[0];
        let inside =
            mapped_source_splices(source, map, 2..2, "!", SourceAffinity::Downstream).unwrap();
        assert_eq!(
            graphite_core::document_edits::apply_splices(source, &inside)
                .unwrap()
                .content,
            "A **!bold** Z"
        );
        let upstream =
            mapped_source_splices(source, map, 6..6, "!", SourceAffinity::Upstream).unwrap();
        assert_eq!(
            graphite_core::document_edits::apply_splices(source, &upstream)
                .unwrap()
                .content,
            "A **bold!** Z"
        );
        let downstream =
            mapped_source_splices(source, map, 6..6, "!", SourceAffinity::Downstream).unwrap();
        assert_eq!(
            graphite_core::document_edits::apply_splices(source, &downstream)
                .unwrap()
                .content,
            "A **bold**! Z"
        );
    }

    #[test]
    fn ordinary_edits_preserve_boundary_spaces_styles_and_link_targets() {
        use crate::typeset::markdown::{literal_retry_splices, mapped_replacement_matches};
        for (source, range, insert, expected) in [
            ("one two", 4..7, "", "one "),
            ("one", 3..3, " ", "one "),
            ("one", 0..0, " ", " one"),
            ("**one**", 3..3, "s", "ones"),
            ("**one two**", 4..7, "", "one "),
            ("[one](https://example.org)", 0..3, "two", "two"),
            ("[one](https://example.org)", 3..3, "s", "ones"),
            ("*word", 5..5, "*", "*word*"),
        ] {
            let before = parse_markdown_to_document_mapped(source, "test.mdx");
            let map = &before.inline_source_maps[0];
            let affinity = SourceAffinity::Downstream;
            let edits =
                mapped_source_splices(source, map, range.clone(), insert, affinity).unwrap();
            let retry = literal_retry_splices(source, map, range.clone(), &edits);
            assert!(
                std::iter::once(edits).chain(retry).any(|candidate| {
                    let content = graphite_core::document_edits::apply_splices(source, &candidate)
                        .unwrap()
                        .content;
                    let parsed = parse_markdown_to_document_mapped(&content, "test.mdx");
                    let next = &parsed.inline_source_maps[0];
                    next.visible_text == expected
                        && mapped_replacement_matches(
                            source,
                            &content,
                            map,
                            next,
                            range.clone(),
                            insert,
                            affinity,
                        )
                }),
                "failed case {source}"
            );
        }
    }

    #[test]
    fn mapped_reparse_rejects_visible_or_style_drift() {
        let source = "A **bold** Z";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        let before = &mapped.inline_source_maps[0];
        let visible = 3..3;
        let edits = mapped_source_splices(
            source,
            before,
            visible.clone(),
            "!",
            SourceAffinity::Downstream,
        )
        .unwrap();
        let updated = graphite_core::document_edits::apply_splices(source, &edits)
            .unwrap()
            .content;
        let parsed = parse_markdown_to_document_mapped(&updated, "test.md");
        assert!(crate::typeset::markdown::mapped_replacement_matches(
            source,
            &updated,
            before,
            &parsed.inline_source_maps[0],
            visible,
            "!",
            SourceAffinity::Downstream,
        ));

        let source = "*word";
        let mapped = parse_markdown_to_document_mapped(source, "test.md");
        let before = &mapped.inline_source_maps[0];
        let edits =
            mapped_source_splices(source, before, 5..5, "*", SourceAffinity::Downstream).unwrap();
        let updated = graphite_core::document_edits::apply_splices(source, &edits)
            .unwrap()
            .content;
        let parsed = parse_markdown_to_document_mapped(&updated, "test.md");
        assert!(!crate::typeset::markdown::mapped_replacement_matches(
            source,
            &updated,
            before,
            &parsed.inline_source_maps[0],
            5..5,
            "*",
            SourceAffinity::Downstream,
        ));
    }

    #[test]
    fn block_ranges_point_into_the_original_markdown_after_math() {
        let source = concat!(
            "---\r\ntitle: Sample\r\n---\r\n",
            "Math \\(é + 1\\) and \\(x\\).\r\n\r\n",
            "## Résumé\r\n\r\n",
            "```text\r\n\\(literal\\)\r\n```\r\n",
        );
        let doc = parse_markdown_to_document(source, "test.mdx");
        assert_eq!(
            source[doc.outline[0].source_range.clone()].trim_end(),
            "## Résumé"
        );
        let Block::CodeFence { source_range, .. } = &doc.blocks[2] else {
            panic!("expected a code fence");
        };
        assert_eq!(
            source[source_range.clone()].trim_end(),
            "```text\r\n\\(literal\\)\r\n```"
        );
    }

    #[test]
    fn nested_checkbox_edits_only_its_own_source_marker() {
        let source = concat!(
            "Intro \\(x\\).\n\n",
            "```text\n- [ ] Inert\n```\n\n",
            "> - [ ] Parent\n>   - [ ] Nested\n\n",
            "1. [ ] Ordered\n",
        );
        let mut doc = parse_markdown_to_document(source, "test.mdx");
        let Block::BlockQuote { blocks, .. } = &doc.blocks[2] else {
            panic!("expected a quote");
        };
        let Block::List { items, .. } = &blocks[0] else {
            panic!("expected a list");
        };
        let nested = items.iter().find(|item| item.depth == 1).unwrap();
        let marker = nested.task_marker_start.unwrap();
        let changed = toggle_task_marker(source, marker).unwrap();
        assert_eq!(changed, source.replace("[ ] Nested", "[x] Nested"));
        assert!(update_task_marker(&mut doc.blocks, marker, true));
        assert_eq!(doc, parse_markdown_to_document(&changed, "test.mdx"));
    }

    #[test]
    fn renders_math_mermaid_code_and_viz_blocks() {
        let math = render_math_tex(r"\frac{a^2 + b^2}{c}", true).expect("math renders");
        assert!(math.svg.contains("<svg"));

        let mermaid =
            render_mermaid_diagram("flowchart LR\nA[Start] --> B[End]").expect("mermaid renders");
        assert!(mermaid.svg.contains("<svg"));
        let raster = mermaid.raster.expect("mermaid rasterizes via resvg");
        assert!(raster.width > 0 && raster.height > 0);
        assert!(
            raster.rgba.chunks_exact(4).any(|px| px[3] > 0),
            "mermaid raster should contain visible pixels"
        );

        let code = highlight_code("ts", "const x: number = 42;");
        assert_eq!(code.len(), 1);
        let unknown = highlight_code("unknownlang", "hello");
        assert_eq!(unknown.len(), 1);

        let y = eval_math_expr("2*x + 1", 3.0).unwrap();
        assert!((y - 7.0).abs() < 1e-9);

        let viz = parse_viz_block(
            r#"{"schemaVersion":1,"kind":"plot","specId":"s","revision":1,"title":"Sine","spec":{"expression":"sin(x)"}}"#,
            false,
        );
        assert!(viz.is_ok());

        let md =
            parse_markdown_to_document("# Title\n\n```mermaid\nflowchart TD\nA-->B\n```", "t.md");
        assert!(matches!(md.blocks.get(1), Some(Block::Mermaid { .. })));
    }

    #[test]
    fn enforces_link_policy_pin_order_and_pdf_cache_cap() {
        assert_eq!(
            classify_link("https://example.com"),
            LinkClassification::ExternalHttp
        );
        assert_eq!(
            classify_link("javascript:alert(1)"),
            LinkClassification::Blocked
        );
        assert_eq!(
            classify_link("./notes.md"),
            LinkClassification::LocalRelative
        );
        assert_eq!(classify_link("#heading"), LinkClassification::Anchor);
        assert_eq!(
            classify_link("mailto:user@example.com"),
            LinkClassification::Mailto
        );
        assert_eq!(classify_link("custom:payload"), LinkClassification::Blocked);

        let mut tabs = vec![
            TypesetTab {
                id: "1".into(),
                path: None,
                title: "A".into(),
                kind: DocumentKind::Markdown,
                pinned: false,
                dirty: false,
                content: String::new(),
                saved_content: String::new(),
                fingerprint: None,
                line_ending: graphite_core::documents::LineEnding::Lf,
                mixed_line_endings: false,
                has_bom: false,
                scroll_offset: 0.0,
                external_conflict: false,
                group_name: None,
            },
            TypesetTab {
                id: "2".into(),
                path: None,
                title: "B".into(),
                kind: DocumentKind::Markdown,
                pinned: true,
                dirty: false,
                content: String::new(),
                saved_content: String::new(),
                fingerprint: None,
                line_ending: graphite_core::documents::LineEnding::Lf,
                mixed_line_endings: false,
                has_bom: false,
                scroll_offset: 0.0,
                external_conflict: false,
                group_name: None,
            },
        ];
        normalize_pin_order(&mut tabs);
        assert_eq!(tabs[0].id, "2");

        let mut pdf = PdfViewerState::new(PathBuf::from("a.pdf"), "fp".into(), 1);
        let page = || PdfPageBitmap::from_rgba(1024, 17_920, vec![0; 70 * 1024 * 1024]).unwrap();
        pdf.insert_cached_page(
            PdfCacheKey {
                generation: 1,
                page_index: 0,
                zoom_milli: 1000,
                rotation: PdfRotation::Deg0,
            },
            page(),
        );
        pdf.insert_cached_page(
            PdfCacheKey {
                generation: 1,
                page_index: 1,
                zoom_milli: 1000,
                rotation: PdfRotation::Deg0,
            },
            page(),
        );
        assert!(pdf.cache_bytes <= MAX_PDF_BITMAP_CACHE_BYTES);
        assert_eq!(pdf.cache.len(), 1);
        let pixel = PdfPageBitmap::from_rgba(1, 1, vec![1, 2, 3, 4]).unwrap();
        assert_eq!(pixel.image.as_bytes(0), Some(&[3, 2, 1, 4][..]));
        assert!(PdfPageBitmap::from_rgba(2, 1, vec![1, 2, 3, 4]).is_none());
    }

    #[test]
    fn parses_nested_lists_images_and_blockquotes() {
        let md = "\
- Outer item

  - Nested item

- Second item

![Diagram alt](diagram.png)

> Quote heading
>
> > Nested quote
";
        let doc = parse_markdown_to_document(md, "Nested");
        let list_count = doc
            .blocks
            .iter()
            .filter(|b| matches!(b, Block::List { .. }))
            .count();
        assert_eq!(list_count, 1);
        if let Block::List { items, .. } = &doc.blocks[0] {
            assert_eq!(items.len(), 3);
        } else {
            panic!("expected list block");
        }
        let has_image = doc.blocks.iter().any(|b| match b {
            Block::Paragraph { inlines, .. } => inlines.iter().any(|i| {
                matches!(i, crate::typeset::document_model::Inline::Image { alt, src } if alt == "Diagram alt" && src == "diagram.png")
            }),
            _ => false,
        });
        assert!(has_image);
        let has_quote = doc
            .blocks
            .iter()
            .any(|b| matches!(b, Block::BlockQuote { blocks, .. } if blocks.len() == 2));
        assert!(has_quote);
    }

    #[test]
    fn smooth_scroll_step_converges_and_settles() {
        use crate::typeset::smooth_scroll::compute_smooth_scroll_step;

        let mut remaining = 144.0_f32;
        let mut total_moved = 0.0_f32;
        for _ in 0..60 {
            let (step, next) = compute_smooth_scroll_step(remaining, 1.0 / 60.0);
            assert!(step > 0.0);
            assert!(next >= 0.0 && next < remaining);
            total_moved += step;
            remaining = next;
            if remaining == 0.0 {
                break;
            }
        }
        assert_eq!(remaining, 0.0);
        assert!((total_moved - 144.0).abs() < 1e-3);

        let (small_step, small_next) = compute_smooth_scroll_step(-0.1, 1.0 / 60.0);
        assert_eq!(small_step, -0.1);
        assert_eq!(small_next, 0.0);
    }

    #[test]
    fn autoscroll_and_scrollbar_geometry_behave_cleanly() {
        use crate::typeset::smooth_scroll::{compute_autoscroll_velocity, compute_scrollbar_thumb};

        assert_eq!(compute_autoscroll_velocity(0.0), 0.0);
        assert_eq!(compute_autoscroll_velocity(-9.5), 0.0);
        assert!(compute_autoscroll_velocity(40.0) > 0.0);
        assert!(compute_autoscroll_velocity(-40.0) < 0.0);
        assert!(compute_autoscroll_velocity(120.0) > compute_autoscroll_velocity(40.0));

        assert_eq!(compute_scrollbar_thumb(600.0, 0.0, 0.0, 592.0), None);
        let (top0, h0) = compute_scrollbar_thumb(500.0, 1500.0, 0.0, 500.0).unwrap();
        assert_eq!(top0, 0.0);
        assert!((h0 - 125.0).abs() < 1e-3);

        let (top_end, h_end) = compute_scrollbar_thumb(500.0, 1500.0, 1500.0, 500.0).unwrap();
        assert!((top_end + h_end - 500.0).abs() < 1e-3);
    }

    #[test]
    fn latex_svg_uses_light_foreground_for_dark_theme() {
        let rendered = render_math_tex(r"\frac{x^2 + 1}{2}", true).expect("math renders");
        assert!(rendered.svg.contains("rgb(244,244,245)"));
        assert!(!rendered.svg.contains("rgb(0,0,0)"));
        assert!(!rendered.svg.contains("rgba(0,0,0,"));
    }

    #[test]
    fn parses_latex_delimiters_code_highlights_sidecar_and_all_viz_presets() {
        use crate::typeset::document_model::Inline;
        use crate::typeset::plot::eval_math_expr_vars;
        use crate::typeset::viz::{ParsedVizSpec, validate_safe_sidecar_path};

        let doc = parse_markdown_to_document(
            "Inline \\(a + b\\) here.\n\n\\[x^2 + y^2\\]\n\n```rust filename=main.rs {2,4-5}\nfn main() {}\n```",
            "t.md",
        );
        assert!(matches!(
            &doc.blocks[0],
            Block::Paragraph { inlines, .. }
                if inlines.iter().any(|i| matches!(i, Inline::MathInline(t) if t == "a + b"))
        ));
        assert!(matches!(
            &doc.blocks[1],
            Block::MathDisplay { tex, .. } if tex == "x^2 + y^2"
        ));
        assert!(matches!(
            &doc.blocks[2],
            Block::CodeFence { filename: Some(f), highlight_lines, .. }
                if f == "main.rs" && highlight_lines == &[2, 4, 5]
        ));

        let mut vars = std::collections::HashMap::new();
        vars.insert("x", 0.0);
        vars.insert("a", 2.0);
        let y = eval_math_expr_vars("sigmoid(0) + clamp(a, 0, 1) + relu(-3)", &vars).unwrap();
        assert!((y - 1.5).abs() < 1e-9);

        assert!(validate_safe_sidecar_path("data/points.csv").is_ok());
        assert!(validate_safe_sidecar_path("../secret.csv").is_err());
        assert!(validate_safe_sidecar_path("https://evil.com/a.csv").is_err());

        for preset in [
            "custom_function",
            "derivative_tangent",
            "riemann_integral",
            "matrix_2x2",
            "vector_projection",
            "probability_distributions",
            "truth_table",
            "projectile_motion",
            "confusion_matrix",
            "gradient_descent",
        ] {
            let block = format!("preset: {preset}\ntitle: Test");
            assert!(parse_viz_block(&block, true).is_ok(), "preset {preset}");
        }

        for algo in [
            "bubble_sort",
            "insertion_sort",
            "selection_sort",
            "merge_sort",
            "quicksort",
            "binary_search",
            "bfs",
            "dfs",
            "dijkstra",
            "fibonacci_dp",
            "knapsack_01",
            "lcs",
        ] {
            let spec = serde_json::json!({
                "schemaVersion": 1,
                "kind": "algorithm",
                "title": algo,
                "spec": { "algorithmId": algo, "params": { "values": "9, 2, 7, 4" } }
            })
            .to_string();
            let parsed = parse_viz_block(&spec, false).expect("algo parses");
            assert!(
                matches!(parsed, ParsedVizSpec::Trace(p) if !p.steps.is_empty()),
                "algo {algo}"
            );
        }
    }

    #[test]
    fn parses_multi_inline_pandoc_footnotes() {
        let md = "Text with `code` or a footnote.^[Markdown files *can* contain `inline` footnotes [with brackets].]";
        let doc = parse_markdown_to_document(md, "t");
        assert_eq!(
            doc.footnotes.get("1").map(String::as_str),
            Some("Markdown files can contain inline footnotes [with brackets].")
        );
    }

    #[test]
    fn typing_into_and_emptying_list_heading_and_quote_leaves_match_validation() {
        use crate::typeset::markdown::mapped_replacement_matches;
        for (empty_src, filled_src) in [("- ", "- x"), ("# ", "# x"), ("> ", "> x")] {
            let before = parse_markdown_to_document_mapped(empty_src, "t.md");
            let edits = mapped_source_splices(
                empty_src,
                &before.inline_source_maps[0],
                0..0,
                "x",
                SourceAffinity::Downstream,
            )
            .expect("insert into empty leaf");
            let applied = graphite_core::document_edits::apply_splices(empty_src, &edits).unwrap();
            assert_eq!(applied.content, filled_src);
            let after = parse_markdown_to_document_mapped(&applied.content, "t.md");
            assert!(
                mapped_replacement_matches(
                    empty_src,
                    &applied.content,
                    &before.inline_source_maps[0],
                    &after.inline_source_maps[0],
                    0..0,
                    "x",
                    SourceAffinity::Downstream,
                ),
                "typing into {empty_src:?} should validate"
            );

            let del_edits = mapped_source_splices(
                &applied.content,
                &after.inline_source_maps[0],
                0..1,
                "",
                SourceAffinity::Downstream,
            )
            .expect("delete last char");
            let emptied =
                graphite_core::document_edits::apply_splices(&applied.content, &del_edits).unwrap();
            assert_eq!(emptied.content, empty_src);
            let re_empty = parse_markdown_to_document_mapped(&emptied.content, "t.md");
            assert!(
                mapped_replacement_matches(
                    &applied.content,
                    &emptied.content,
                    &after.inline_source_maps[0],
                    &re_empty.inline_source_maps[0],
                    0..1,
                    "",
                    SourceAffinity::Downstream,
                ),
                "emptying {filled_src:?} should validate"
            );
        }
    }

    #[test]
    fn deleting_across_soft_break_before_formatted_text_preserves_formatting() {
        let source = "line one\n**line two**";
        let before = parse_markdown_to_document_mapped(source, "t.md");
        let map = &before.inline_source_maps[0];
        let br = map
            .segments
            .iter()
            .find(|s| s.kind == InlineSourceKind::SoftBreak)
            .expect("soft break segment");
        let edits = mapped_source_splices(
            source,
            map,
            br.visible.clone(),
            " ",
            SourceAffinity::Downstream,
        )
        .expect("replace soft break before bold");
        let applied = graphite_core::document_edits::apply_splices(source, &edits).unwrap();
        assert_eq!(applied.content, "line one **line two**");
    }

    #[test]
    fn empty_list_item_indents_and_outdents_cleanly() {
        use crate::typeset::markdown::mapped_list_indent_splice;
        let source = "- one\n- ";
        let before = parse_markdown_to_document_mapped(source, "t.md");
        let empty_map = &before.inline_source_maps[1];
        let indent_splice =
            mapped_list_indent_splice(source, empty_map, true).expect("indent empty list item");
        let indented = graphite_core::document_edits::apply_splices(
            source,
            std::slice::from_ref(&indent_splice),
        )
        .unwrap();
        assert_eq!(indented.content, "- one\n  - ");

        let after = parse_markdown_to_document_mapped(&indented.content, "t.md");
        let outdent_splice =
            mapped_list_indent_splice(&indented.content, &after.inline_source_maps[1], false)
                .expect("outdent empty list item");
        let outdented = graphite_core::document_edits::apply_splices(
            &indented.content,
            std::slice::from_ref(&outdent_splice),
        )
        .unwrap();
        assert_eq!(outdented.content, source);
    }

    #[test]
    fn toggle_mark_after_preceding_bold_uses_downstream_start_affinity() {
        use crate::typeset::markdown::{mapped_format_matches, mapped_toggle_mark_splices};
        let source = "**a**b";
        let before = parse_markdown_to_document_mapped(source, "t.md");
        let map = &before.inline_source_maps[0];
        let edits = mapped_toggle_mark_splices(
            source,
            map,
            1..2,
            InlineMark::Emphasis,
            SourceAffinity::Upstream,
        )
        .expect("italicize b after bold a");
        let applied = graphite_core::document_edits::apply_splices(source, &edits).unwrap();
        assert_eq!(applied.content, "**a***b*");
        let after = parse_markdown_to_document_mapped(&applied.content, "t.md");
        assert!(mapped_format_matches(
            source,
            &applied.content,
            map,
            &after.inline_source_maps[0],
            1..2,
            InlineMark::Emphasis,
            true,
        ));
    }

    #[test]
    fn auto_aligns_numeric_currency_and_percentage_columns_unless_overridden() {
        use crate::typeset::document_model::{
            TableAlignment, effective_table_alignment, is_numeric_table_value,
        };
        assert!(is_numeric_table_value("1,280"));
        assert!(is_numeric_table_value("74%"));
        assert!(is_numeric_table_value("$42.50"));
        assert!(is_numeric_table_value("-19.5"));
        assert!(!is_numeric_table_value("Alpha"));
        assert!(!is_numeric_table_value("1,280 units"));
        assert!(!is_numeric_table_value(""));

        let nums = ["1,280", "74%", "$12.00"];
        assert_eq!(
            effective_table_alignment(TableAlignment::None, nums.iter().copied()),
            TableAlignment::Right
        );
        assert_eq!(
            effective_table_alignment(TableAlignment::Left, nums.iter().copied()),
            TableAlignment::Left
        );

        let mixed = ["1,280", "N/A"];
        assert_eq!(
            effective_table_alignment(TableAlignment::None, mixed.iter().copied()),
            TableAlignment::Left
        );

        let source = "| Name | Score | Manual |\n| --- | --- | :--- |\n| A | 1,280 | 10 |\n| B | 74% | 20 |\n";
        let doc = parse_markdown_to_document(source, "t.md");
        let [Block::Table { alignments, .. }] = doc.blocks.as_slice() else {
            panic!("expected table");
        };
        assert_eq!(
            alignments,
            &[
                TableAlignment::None,
                TableAlignment::None,
                TableAlignment::Left
            ]
        );
    }

    #[test]
    fn table_cell_br_maps_to_hard_break_newline() {
        let source = "| A | B |\n| --- | --- |\n| one<br>two | three |\n";
        let mapped = parse_markdown_to_document_mapped(source, "t.md");
        let cell_map = &mapped.inline_source_maps[2];
        assert_eq!(cell_map.visible_text, "one\ntwo");
    }
}
