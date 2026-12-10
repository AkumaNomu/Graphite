#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::typeset::code::highlight_code;
    use crate::typeset::document_model::{Block, Inline, update_task_marker};
    use crate::typeset::link_policy::{LinkClassification, classify_link};
    use crate::typeset::markdown::{parse_markdown_to_document, toggle_task_marker};
    use crate::typeset::math::render_math_tex;
    use crate::typeset::mermaid::render_mermaid_diagram;
    use crate::typeset::pdf::{
        MAX_PDF_BITMAP_CACHE_BYTES, PdfCacheKey, PdfPageBitmap, PdfRotation, PdfViewerState,
    };
    use crate::typeset::plot::eval_math_expr;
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
                has_bom: false,
                scroll_offset: 0.0,
                external_conflict: false,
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
                has_bom: false,
                scroll_offset: 0.0,
                external_conflict: false,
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
}
