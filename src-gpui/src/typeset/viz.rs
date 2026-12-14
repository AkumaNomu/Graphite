use std::collections::{HashMap, VecDeque};
use std::path::Path;

use serde_json::Value;

use crate::typeset::playback::{TracePlayer, TraceStep};
use crate::typeset::plot::{
    PlotSeries, eval_math_expr_vars, sample_function_series, sample_function_series_vars,
};

pub const MAX_VIZ_BLOCK_CHARS: usize = 128 * 1024;

#[derive(Debug, Clone)]
pub enum ParsedVizSpec {
    Plot {
        title: String,
        series: Vec<PlotSeries>,
    },
    BarChart {
        title: String,
        labels: Vec<String>,
        values: Vec<f64>,
    },
    Matrix {
        title: String,
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Mermaid {
        title: String,
        source: String,
    },
    Latex {
        title: String,
        tex: String,
    },
    Trace(TracePlayer),
    Summary {
        title: String,
        kind: String,
        description: String,
    },
}

pub fn validate_safe_sidecar_path(raw: &str) -> Result<&str, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Sidecar path cannot be empty.".to_string());
    }
    if trimmed.contains("://") || trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return Err(format!(
            "Disallowed absolute or URL sidecar path: '{trimmed}'"
        ));
    }
    if Path::new(trimmed).is_absolute() {
        return Err(format!("Absolute sidecar path rejected: '{trimmed}'"));
    }
    for comp in Path::new(trimmed).components() {
        if matches!(
            comp,
            std::path::Component::ParentDir | std::path::Component::Prefix(_)
        ) {
            return Err(format!(
                "Parent traversal rejected in sidecar path: '{trimmed}'"
            ));
        }
    }
    Ok(trimmed)
}

fn load_sidecar_text(doc_dir: Option<&Path>, raw_path: &str) -> Result<String, String> {
    let safe = validate_safe_sidecar_path(raw_path)?;
    let Some(dir) = doc_dir else {
        return Err(format!(
            "Cannot load relative sidecar '{safe}' without a document path."
        ));
    };
    let joined = dir.join(safe);
    std::fs::read_to_string(&joined)
        .map_err(|err| format!("Failed to read sidecar '{safe}': {err}"))
}

pub fn parse_viz_block(raw: &str, is_chart_preset: bool) -> Result<ParsedVizSpec, String> {
    parse_viz_block_with_dir(raw, is_chart_preset, None)
}

pub fn parse_viz_block_with_dir(
    raw: &str,
    is_chart_preset: bool,
    doc_dir: Option<&Path>,
) -> Result<ParsedVizSpec, String> {
    if raw.len() > MAX_VIZ_BLOCK_CHARS {
        return Err(format!("Viz block exceeds {MAX_VIZ_BLOCK_CHARS} chars."));
    }
    if is_chart_preset {
        return parse_chart_preset(raw, doc_dir);
    }

    let val: Value =
        serde_json::from_str(raw).map_err(|err| format!("Invalid workspace-viz JSON: {err}"))?;
    let schema = val.get("schemaVersion").and_then(|v| v.as_u64());
    if schema != Some(1) {
        return Err("workspace-viz requires schemaVersion: 1".to_string());
    }
    let kind = val
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("diagram")
        .to_string();
    let title = val
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Visualization")
        .to_string();

    if kind == "plot" {
        let spec = val.get("spec").unwrap_or(&Value::Null);
        if let Some(preset_id) = spec.get("presetId").and_then(|v| v.as_str()) {
            let params = spec.get("params").unwrap_or(&Value::Null);
            return build_plot_preset(&title, preset_id, params, doc_dir);
        }
        let expr = spec
            .get("expression")
            .and_then(|v| v.as_str())
            .unwrap_or("sin(x)");
        let x_min = spec
            .get("xMin")
            .and_then(|v| v.as_f64())
            .unwrap_or(-std::f64::consts::TAU);
        let x_max = spec
            .get("xMax")
            .and_then(|v| v.as_f64())
            .unwrap_or(std::f64::consts::TAU);
        let series = sample_function_series(expr, expr, x_min, x_max, 96)?;
        return Ok(ParsedVizSpec::Plot {
            title,
            series: vec![series],
        });
    }

    if kind == "mermaid" {
        let source = val
            .get("spec")
            .and_then(|s| s.get("source").or_else(|| s.get("mermaid")))
            .and_then(|v| v.as_str())
            .unwrap_or("flowchart LR\nA-->B")
            .to_string();
        return Ok(ParsedVizSpec::Mermaid { title, source });
    }

    if kind == "latex" {
        let tex = val
            .get("spec")
            .and_then(|s| s.get("tex").or_else(|| s.get("latex")))
            .and_then(|v| v.as_str())
            .unwrap_or("f(x) = x^2")
            .to_string();
        return Ok(ParsedVizSpec::Latex { title, tex });
    }

    if kind == "algorithm" || kind == "trace" {
        let spec = val.get("spec").unwrap_or(&Value::Null);
        let origin = spec
            .get("origin")
            .and_then(|v| v.as_str())
            .unwrap_or("authored_demonstration")
            .to_string();
        let mut steps: Vec<TraceStep> = spec
            .get("steps")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let mut pseudocode: Vec<String> = Vec::new();
        if steps.is_empty() {
            let algo_id = spec
                .get("algorithmId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let params = spec.get("params").unwrap_or(&Value::Null);
            let values_str = params
                .get("values")
                .and_then(|v| v.as_str())
                .unwrap_or("34, 12, 48, 7, 25, 19, 41");
            let initial: Vec<f64> = values_str
                .split([',', ' '])
                .filter_map(|s| s.trim().parse::<f64>().ok())
                .take(64)
                .collect();
            let (gen_steps, code) = generate_algorithm_trace(algo_id, initial, params);
            steps = gen_steps;
            pseudocode = code;
        }
        return Ok(ParsedVizSpec::Trace(
            TracePlayer::new(origin, title, steps).with_pseudocode(pseudocode),
        ));
    }

    let description = val
        .get("spec")
        .and_then(|s| s.get("summary").or_else(|| s.get("description")))
        .and_then(|v| v.as_str())
        .unwrap_or("Interactive diagram specification")
        .to_string();
    Ok(ParsedVizSpec::Summary {
        title,
        kind,
        description,
    })
}

fn build_plot_preset(
    title: &str,
    preset_id: &str,
    params: &Value,
    doc_dir: Option<&Path>,
) -> Result<ParsedVizSpec, String> {
    let norm = preset_id.to_ascii_lowercase();
    if norm.contains("custom") || norm.contains("function_plot") || norm.contains("func") {
        let expr = params
            .get("expression")
            .and_then(|v| v.as_str())
            .unwrap_or("a * sin(x) + 0.2 * x^2");
        let a = params.get("a").and_then(|v| v.as_f64()).unwrap_or(1.5);
        let b = params.get("b").and_then(|v| v.as_f64()).unwrap_or(1.0);
        let c = params.get("c").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let x_min = params.get("xMin").and_then(|v| v.as_f64()).unwrap_or(-6.0);
        let x_max = params.get("xMax").and_then(|v| v.as_f64()).unwrap_or(6.0);
        let mut vars = HashMap::new();
        vars.insert("a", a);
        vars.insert("b", b);
        vars.insert("c", c);
        let series = sample_function_series_vars(expr, expr, x_min, x_max, 128, &vars)?;
        return Ok(ParsedVizSpec::Plot {
            title: title.to_string(),
            series: vec![series],
        });
    }

    if norm.contains("derivative") || norm.contains("tangent") {
        let expr = params
            .get("expression")
            .and_then(|v| v.as_str())
            .unwrap_or("x^3 - 3*x");
        let x0 = params.get("x0").and_then(|v| v.as_f64()).unwrap_or(1.1);
        let h = params
            .get("secantH")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0);
        let mut vars = HashMap::new();
        vars.insert("x", x0);
        let y0 = eval_math_expr_vars(expr, &vars).unwrap_or(0.0);
        vars.insert("x", x0 + 1e-4);
        let y_plus = eval_math_expr_vars(expr, &vars).unwrap_or(y0);
        vars.insert("x", x0 - 1e-4);
        let y_minus = eval_math_expr_vars(expr, &vars).unwrap_or(y0);
        let slope = (y_plus - y_minus) / 2e-4;
        vars.insert("x", x0 + h);
        let yh = eval_math_expr_vars(expr, &vars).unwrap_or(y0);
        let sec_slope = (yh - y0) / h.max(1e-4);
        let curve = sample_function_series(expr, "f(x)", -4.0, 4.0, 120)?;
        let tangent = PlotSeries {
            label: format!("Tangent (m={slope:.2})"),
            points: (-40..=40)
                .map(|i| {
                    let x = i as f64 * 0.1;
                    (x, y0 + slope * (x - x0))
                })
                .collect(),
        };
        let secant = PlotSeries {
            label: format!("Secant (m={sec_slope:.2})"),
            points: vec![(x0, y0), (x0 + h, yh)],
        };
        return Ok(ParsedVizSpec::Plot {
            title: title.to_string(),
            series: vec![curve, tangent, secant],
        });
    }

    if norm.contains("riemann") || norm.contains("integral") {
        let expr = params
            .get("expression")
            .and_then(|v| v.as_str())
            .unwrap_or("0.25*x^2 + 0.5");
        let a = params.get("a").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let b = params.get("b").and_then(|v| v.as_f64()).unwrap_or(4.0);
        let n = params
            .get("n")
            .and_then(|v| v.as_u64())
            .unwrap_or(8)
            .clamp(1, 80) as usize;
        let dx = (b - a) / n as f64;
        let mut labels = Vec::with_capacity(n);
        let mut values = Vec::with_capacity(n);
        let mut vars = HashMap::new();
        for i in 0..n {
            let mid = a + (i as f64 + 0.5) * dx;
            vars.insert("x", mid);
            let y = eval_math_expr_vars(expr, &vars).unwrap_or(0.0);
            labels.push(format!("{mid:.1}"));
            values.push(y.max(0.0));
        }
        return Ok(ParsedVizSpec::BarChart {
            title: title.to_string(),
            labels,
            values,
        });
    }

    if norm.contains("matrix") {
        let a = params.get("a").and_then(|v| v.as_f64()).unwrap_or(1.2);
        let b = params.get("b").and_then(|v| v.as_f64()).unwrap_or(0.5);
        let c = params.get("c").and_then(|v| v.as_f64()).unwrap_or(-0.3);
        let d = params.get("d").and_then(|v| v.as_f64()).unwrap_or(1.0);
        let square = PlotSeries {
            label: "Unit Square".to_string(),
            points: vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
        };
        let transformed = PlotSeries {
            label: "Transformed".to_string(),
            points: vec![(0.0, 0.0), (a, c), (a + b, c + d), (b, d), (0.0, 0.0)],
        };
        return Ok(ParsedVizSpec::Plot {
            title: title.to_string(),
            series: vec![square, transformed],
        });
    }

    if norm.contains("vector") || norm.contains("projection") {
        let ux = params.get("ux").and_then(|v| v.as_f64()).unwrap_or(3.0);
        let uy = params.get("uy").and_then(|v| v.as_f64()).unwrap_or(2.0);
        let vx = params.get("vx").and_then(|v| v.as_f64()).unwrap_or(4.0);
        let vy = params.get("vy").and_then(|v| v.as_f64()).unwrap_or(0.5);
        let denom = (vx * vx + vy * vy).max(1e-9);
        let scale = (ux * vx + uy * vy) / denom;
        let px_v = vx * scale;
        let py_v = vy * scale;
        return Ok(ParsedVizSpec::Plot {
            title: title.to_string(),
            series: vec![
                PlotSeries {
                    label: "u".to_string(),
                    points: vec![(0.0, 0.0), (ux, uy)],
                },
                PlotSeries {
                    label: "v".to_string(),
                    points: vec![(0.0, 0.0), (vx, vy)],
                },
                PlotSeries {
                    label: "proj_v(u)".to_string(),
                    points: vec![(0.0, 0.0), (px_v, py_v)],
                },
            ],
        });
    }

    if norm.contains("probab") || norm.contains("dist") || norm.contains("normal") {
        let mean = params.get("mean").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let std = params
            .get("stdDev")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0)
            .max(0.1);
        let pts = (0..=120)
            .map(|i| {
                let x = mean - 4.0 * std + (i as f64 / 120.0) * 8.0 * std;
                let z = (x - mean) / std;
                let y = (-0.5 * z * z).exp() / (std * (2.0 * std::f64::consts::PI).sqrt());
                (x, y)
            })
            .collect();
        return Ok(ParsedVizSpec::Plot {
            title: title.to_string(),
            series: vec![PlotSeries {
                label: format!("N({mean:.1}, {std:.1}²)"),
                points: pts,
            }],
        });
    }

    if norm.contains("truth") {
        let headers = vec![
            "A".into(),
            "B".into(),
            "A AND B".into(),
            "A OR B".into(),
            "A XOR B".into(),
        ];
        let rows = [(false, false), (false, true), (true, false), (true, true)]
            .into_iter()
            .map(|(a, b)| {
                let fmt = |v: bool| if v { "1" } else { "0" }.to_string();
                vec![fmt(a), fmt(b), fmt(a && b), fmt(a || b), fmt(a ^ b)]
            })
            .collect();
        return Ok(ParsedVizSpec::Matrix {
            title: title.to_string(),
            headers,
            rows,
        });
    }

    if norm.contains("projectile") {
        let v0 = params.get("v0").and_then(|v| v.as_f64()).unwrap_or(20.0);
        let angle_deg = params.get("angle").and_then(|v| v.as_f64()).unwrap_or(45.0);
        let g = params
            .get("g")
            .and_then(|v| v.as_f64())
            .unwrap_or(9.81)
            .max(0.1);
        let rad = angle_deg.to_radians();
        let vx = v0 * rad.cos();
        let vy = v0 * rad.sin();
        let t_total = (2.0 * vy / g).max(0.2);
        let pts = (0..=80)
            .map(|i| {
                let t = (i as f64 / 80.0) * t_total;
                (vx * t, (vy * t - 0.5 * g * t * t).max(0.0))
            })
            .collect();
        return Ok(ParsedVizSpec::Plot {
            title: title.to_string(),
            series: vec![PlotSeries {
                label: format!("v0={v0}, θ={angle_deg}°"),
                points: pts,
            }],
        });
    }

    if norm.contains("confusion") {
        let tp = params.get("tp").and_then(|v| v.as_u64()).unwrap_or(42);
        let fp = params.get("fp").and_then(|v| v.as_u64()).unwrap_or(5);
        let fn_c = params.get("fn").and_then(|v| v.as_u64()).unwrap_or(3);
        let tn = params.get("tn").and_then(|v| v.as_u64()).unwrap_or(50);
        return Ok(ParsedVizSpec::Matrix {
            title: title.to_string(),
            headers: vec!["".into(), "Pred +".into(), "Pred -".into()],
            rows: vec![
                vec![
                    "Actual +".into(),
                    format!("TP: {tp}"),
                    format!("FN: {fn_c}"),
                ],
                vec!["Actual -".into(), format!("FP: {fp}"), format!("TN: {tn}")],
            ],
        });
    }

    if norm.contains("gradient") {
        let lr = params
            .get("lr")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.2)
            .clamp(0.01, 0.9);
        let mut x = params.get("startX").and_then(|v| v.as_f64()).unwrap_or(4.0);
        let curve = sample_function_series("x^2", "Loss f(x)=x^2", -5.0, 5.0, 100)?;
        let mut path_pts = Vec::new();
        for _ in 0..15 {
            path_pts.push((x, x * x));
            x -= lr * (2.0 * x);
        }
        return Ok(ParsedVizSpec::Plot {
            title: title.to_string(),
            series: vec![
                curve,
                PlotSeries {
                    label: format!("GD lr={lr:.2}"),
                    points: path_pts,
                },
            ],
        });
    }

    if norm.contains("csv") || norm == "viz.data.series-chart" {
        let raw_csv = if let Some(inline) = params.get("csvData").and_then(|v| v.as_str()) {
            inline.to_string()
        } else if let Some(sidecar) = params
            .get("csvPath")
            .or_else(|| params.get("sidecarPath"))
            .and_then(|v| v.as_str())
        {
            load_sidecar_text(doc_dir, sidecar)?
        } else {
            return Err("csv_chart requires csvData or csvPath".to_string());
        };
        let chart_type = params
            .get("chartType")
            .or_else(|| params.get("chartMode"))
            .and_then(|v| v.as_str())
            .unwrap_or("bar");
        let mut labels = Vec::new();
        let mut values = Vec::new();
        let mut xy_pts = Vec::new();
        let mut x_header = String::new();
        for (idx, line) in raw_csv.lines().enumerate() {
            let parts: Vec<&str> = line.split(',').map(str::trim).collect();
            if parts.len() >= 2 {
                if idx == 0 && parts[1].parse::<f64>().is_err() {
                    x_header = parts[0].to_string();
                    continue;
                }
                if let Ok(v) = parts[1].parse::<f64>() {
                    let raw_label = parts[0];
                    let display_label = if x_header.eq_ignore_ascii_case("quarter")
                        && raw_label.chars().all(|c| c.is_ascii_digit())
                        && !raw_label.is_empty()
                    {
                        format!("Q{raw_label}")
                    } else {
                        raw_label.to_string()
                    };
                    labels.push(display_label);
                    values.push(v);
                    let x_val = raw_label.parse::<f64>().unwrap_or(xy_pts.len() as f64);
                    xy_pts.push((x_val, v));
                }
            }
        }
        if chart_type == "line" || chart_type == "scatter" {
            return Ok(ParsedVizSpec::Plot {
                title: title.to_string(),
                series: vec![PlotSeries {
                    label: title.to_string(),
                    points: xy_pts,
                }],
            });
        }
        return Ok(ParsedVizSpec::BarChart {
            title: title.to_string(),
            labels,
            values,
        });
    }

    Ok(ParsedVizSpec::Summary {
        title: title.to_string(),
        kind: preset_id.to_string(),
        description: "Graffiti chart preset".to_string(),
    })
}

fn generate_algorithm_trace(
    algo_id: &str,
    mut arr: Vec<f64>,
    params: &Value,
) -> (Vec<TraceStep>, Vec<String>) {
    if arr.is_empty() {
        arr = vec![34.0, 12.0, 48.0, 7.0, 25.0, 19.0, 41.0];
    }
    let mut steps = Vec::new();
    let mut step_num = 0usize;
    let mut push = |label: String,
                    array: Vec<f64>,
                    highlights: Vec<usize>,
                    line_index: Option<usize>,
                    variables: Vec<(String, String)>,
                    graph_states: Vec<(String, String)>,
                    dp_row: Vec<String>| {
        steps.push(TraceStep {
            step: step_num,
            label,
            array,
            highlights,
            sorted: Vec::new(),
            line_index,
            variables,
            graph_states,
            dp_row,
        });
        step_num += 1;
    };

    match algo_id {
        "insertion_sort" => {
            let code = vec![
                "for i from 1 to n - 1:".into(),
                "  key = arr[i]; j = i - 1".into(),
                "  while j >= 0 and arr[j] > key:".into(),
                "    arr[j + 1] = arr[j]; j = j - 1".into(),
                "  arr[j + 1] = key".into(),
            ];
            push(
                "Initial array".into(),
                arr.clone(),
                vec![],
                Some(0),
                vec![],
                vec![],
                vec![],
            );
            for i in 1..arr.len() {
                let key = arr[i];
                let mut j = i;
                while j > 0 && arr[j - 1] > key {
                    arr[j] = arr[j - 1];
                    j -= 1;
                    push(
                        format!("Shift into index {j}"),
                        arr.clone(),
                        vec![j, j + 1],
                        Some(3),
                        vec![
                            ("i".into(), i.to_string()),
                            ("key".into(), format!("{key:.0}")),
                        ],
                        vec![],
                        vec![],
                    );
                }
                arr[j] = key;
                push(
                    format!("Insert {key:.0} at {j}"),
                    arr.clone(),
                    vec![j],
                    Some(4),
                    vec![("i".into(), i.to_string())],
                    vec![],
                    vec![],
                );
            }
            push("Sorted".into(), arr, vec![], None, vec![], vec![], vec![]);
            (steps, code)
        }
        "selection_sort" => {
            let code = vec![
                "for i from 0 to n - 2:".into(),
                "  min_idx = i".into(),
                "  for j from i + 1 to n - 1: if arr[j] < arr[min_idx]: min_idx = j".into(),
                "  swap arr[i], arr[min_idx]".into(),
            ];
            push(
                "Initial array".into(),
                arr.clone(),
                vec![],
                Some(0),
                vec![],
                vec![],
                vec![],
            );
            for i in 0..arr.len().saturating_sub(1) {
                let mut min_idx = i;
                for j in (i + 1)..arr.len() {
                    if arr[j] < arr[min_idx] {
                        min_idx = j;
                    }
                }
                arr.swap(i, min_idx);
                push(
                    format!("Place min at index {i}"),
                    arr.clone(),
                    vec![i, min_idx],
                    Some(3),
                    vec![
                        ("i".into(), i.to_string()),
                        ("min".into(), min_idx.to_string()),
                    ],
                    vec![],
                    vec![],
                );
            }
            push("Sorted".into(), arr, vec![], None, vec![], vec![], vec![]);
            (steps, code)
        }
        "merge_sort" => {
            let code = vec![
                "function mergeSort(l, r):".into(),
                "  if l >= r: return".into(),
                "  mid = (l + r) / 2; mergeSort(l, mid); mergeSort(mid+1, r)".into(),
                "  merge(l, mid, r)".into(),
            ];
            push(
                "Initial array".into(),
                arr.clone(),
                vec![],
                Some(0),
                vec![],
                vec![],
                vec![],
            );
            let n = arr.len();
            let mut width = 1usize;
            while width < n {
                let mut start = 0usize;
                while start < n {
                    let mid = (start + width).min(n);
                    let end = (start + 2 * width).min(n);
                    if mid < end {
                        let mut merged = Vec::with_capacity(end - start);
                        let (mut l, mut r) = (start, mid);
                        while l < mid && r < end {
                            if arr[l] <= arr[r] {
                                merged.push(arr[l]);
                                l += 1;
                            } else {
                                merged.push(arr[r]);
                                r += 1;
                            }
                        }
                        merged.extend_from_slice(&arr[l..mid]);
                        merged.extend_from_slice(&arr[r..end]);
                        arr[start..end].copy_from_slice(&merged);
                        push(
                            format!("Merge [{start}..{end})"),
                            arr.clone(),
                            (start..end).collect(),
                            Some(3),
                            vec![("width".into(), width.to_string())],
                            vec![],
                            vec![],
                        );
                    }
                    start += 2 * width;
                }
                width *= 2;
            }
            push("Sorted".into(), arr, vec![], None, vec![], vec![], vec![]);
            (steps, code)
        }
        "quicksort" => {
            let code = vec![
                "function quicksort(lo, hi):".into(),
                "  pivot = arr[hi]".into(),
                "  partition elements < pivot left, >= pivot right".into(),
                "  recurse(lo, p - 1); recurse(p + 1, hi)".into(),
            ];
            push(
                "Initial array".into(),
                arr.clone(),
                vec![],
                Some(0),
                vec![],
                vec![],
                vec![],
            );
            fn qs(
                arr: &mut [f64],
                lo: isize,
                hi: isize,
                out: &mut Vec<(
                    String,
                    Vec<f64>,
                    Vec<usize>,
                    Option<usize>,
                    Vec<(String, String)>,
                )>,
            ) {
                if lo >= hi || lo < 0 {
                    return;
                }
                let (lo_u, hi_u) = (lo as usize, hi as usize);
                let pivot = arr[hi_u];
                let mut i = lo_u;
                for j in lo_u..hi_u {
                    if arr[j] < pivot {
                        arr.swap(i, j);
                        i += 1;
                    }
                }
                arr.swap(i, hi_u);
                out.push((
                    format!("Pivot {pivot:.0} -> index {i}"),
                    arr.to_vec(),
                    vec![i],
                    Some(2),
                    vec![
                        ("pivot".into(), format!("{pivot:.0}")),
                        ("lo".into(), lo_u.to_string()),
                        ("hi".into(), hi_u.to_string()),
                    ],
                ));
                qs(arr, lo, i as isize - 1, out);
                qs(arr, i as isize + 1, hi, out);
            }
            let mut raw = Vec::new();
            let hi = arr.len() as isize - 1;
            qs(&mut arr, 0, hi, &mut raw);
            for (lbl, a, hl, li, vars) in raw {
                push(lbl, a, hl, li, vars, vec![], vec![]);
            }
            push("Sorted".into(), arr, vec![], None, vec![], vec![], vec![]);
            (steps, code)
        }
        "binary_search" => {
            arr.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let target = params
                .get("target")
                .and_then(|v| v.as_f64())
                .unwrap_or_else(|| arr[arr.len() / 2]);
            let code = vec![
                "lo = 0; hi = n - 1".into(),
                "while lo <= hi:".into(),
                "  mid = (lo + hi) / 2".into(),
                "  if arr[mid] == target: return mid".into(),
                "  else if arr[mid] < target: lo = mid + 1 else hi = mid - 1".into(),
            ];
            let (mut lo, mut hi) = (0isize, arr.len() as isize - 1);
            let mut found = None;
            while lo <= hi {
                let mid = ((lo + hi) / 2) as usize;
                push(
                    format!("Check mid={mid} ({:.0} vs {target:.0})", arr[mid]),
                    arr.clone(),
                    vec![mid],
                    Some(2),
                    vec![
                        ("lo".into(), lo.to_string()),
                        ("hi".into(), hi.to_string()),
                        ("mid".into(), mid.to_string()),
                    ],
                    vec![],
                    vec![],
                );
                if (arr[mid] - target).abs() < 1e-6 {
                    found = Some(mid);
                    break;
                } else if arr[mid] < target {
                    lo = mid as isize + 1;
                } else {
                    hi = mid as isize - 1;
                }
            }
            let final_hl = found.into_iter().collect();
            push(
                found.map_or_else(
                    || format!("Target {target:.0} not found"),
                    |ix| format!("Found {target:.0} at index {ix}"),
                ),
                arr,
                final_hl,
                Some(3),
                vec![],
                vec![],
                vec![],
            );
            (steps, code)
        }
        "bfs" | "dfs" | "dijkstra" => {
            let nodes = ["A", "B", "C", "D", "E", "F"];
            let adj: [(&str, &[(&str, u32)]); 6] = [
                ("A", &[("B", 4), ("C", 2)]),
                ("B", &[("C", 1), ("D", 5)]),
                ("C", &[("D", 8), ("E", 10)]),
                ("D", &[("E", 2), ("F", 6)]),
                ("E", &[("F", 3)]),
                ("F", &[]),
            ];
            let adj_map: HashMap<&str, &[(&str, u32)]> = adj.into_iter().collect();
            let code = if algo_id == "bfs" {
                vec![
                    "queue = [start]; visited = {start}".into(),
                    "while queue not empty: u = pop_front()".into(),
                    "  for v in neighbors(u): visit & enqueue(v)".into(),
                ]
            } else if algo_id == "dfs" {
                vec![
                    "stack = [start]".into(),
                    "while stack not empty: u = pop()".into(),
                    "  if u unvisited: visit(u); push neighbors".into(),
                ]
            } else {
                vec![
                    "dist[start] = 0; others = inf".into(),
                    "pick unvisited u with min dist[u]".into(),
                    "relax edges (u, v, w): dist[v] = min(dist[v], dist[u] + w)".into(),
                ]
            };
            let mut visited: Vec<&str> = Vec::new();
            let mut frontier: VecDeque<&str> = VecDeque::from(["A"]);
            while let Some(u) = if algo_id == "dfs" {
                frontier.pop_back()
            } else {
                frontier.pop_front()
            } {
                if visited.contains(&u) {
                    continue;
                }
                visited.push(u);
                for &(v, _) in adj_map.get(u).copied().unwrap_or(&[]) {
                    if !visited.contains(&v) && !frontier.contains(&v) {
                        frontier.push_back(v);
                    }
                }
                let gstates: Vec<(String, String)> = nodes
                    .iter()
                    .map(|&n| {
                        let st = if n == u {
                            "current"
                        } else if visited.contains(&n) {
                            "visited"
                        } else if frontier.contains(&n) {
                            "frontier"
                        } else {
                            "unvisited"
                        };
                        (n.to_string(), st.to_string())
                    })
                    .collect();
                push(
                    format!("{} visit {u}", algo_id.to_ascii_uppercase()),
                    vec![],
                    vec![],
                    Some(1),
                    vec![
                        ("current".into(), u.to_string()),
                        ("visited".into(), visited.join(",")),
                    ],
                    gstates,
                    vec![],
                );
            }
            (steps, code)
        }
        "fibonacci_dp" => {
            let n = (params.get("n").and_then(|v| v.as_u64()).unwrap_or(7) as usize).clamp(2, 16);
            let code = vec![
                "dp[0] = 0; dp[1] = 1".into(),
                "for i from 2 to n:".into(),
                "  dp[i] = dp[i - 1] + dp[i - 2]".into(),
            ];
            let mut dp = vec![0.0_f64; n + 1];
            dp[1] = 1.0;
            push(
                "Base dp[0]=0, dp[1]=1".into(),
                dp.clone(),
                vec![0, 1],
                Some(0),
                vec![],
                vec![],
                dp.iter().map(|v| format!("{v:.0}")).collect(),
            );
            for i in 2..=n {
                dp[i] = dp[i - 1] + dp[i - 2];
                push(
                    format!("dp[{i}] = {:.0}", dp[i]),
                    dp.clone(),
                    vec![i, i - 1, i - 2],
                    Some(2),
                    vec![
                        ("i".into(), i.to_string()),
                        ("dp[i]".into(), format!("{:.0}", dp[i])),
                    ],
                    vec![],
                    dp.iter().map(|v| format!("{v:.0}")).collect(),
                );
            }
            (steps, code)
        }
        "knapsack_01" => {
            let weights = [1usize, 3, 4];
            let values = [15.0_f64, 20.0, 30.0];
            let cap = 4usize;
            let code = vec![
                "dp[0..W] = 0".into(),
                "for item (w, val): for c from W down to w:".into(),
                "  dp[c] = max(dp[c], dp[c - w] + val)".into(),
            ];
            let mut dp = vec![0.0_f64; cap + 1];
            push(
                "Init dp[0..4]=0".into(),
                dp.clone(),
                vec![],
                Some(0),
                vec![],
                vec![],
                dp.iter().map(|v| format!("{v:.0}")).collect(),
            );
            for (&w, &val) in weights.iter().zip(&values) {
                for c in (w..=cap).rev() {
                    dp[c] = dp[c].max(dp[c - w] + val);
                }
                push(
                    format!("Consider item w={w}, v={val:.0}"),
                    dp.clone(),
                    vec![w],
                    Some(2),
                    vec![
                        ("w".into(), w.to_string()),
                        ("v".into(), format!("{val:.0}")),
                    ],
                    vec![],
                    dp.iter().map(|v| format!("{v:.0}")).collect(),
                );
            }
            (steps, code)
        }
        "lcs" => {
            let a = params
                .get("a")
                .and_then(|v| v.as_str())
                .unwrap_or("ABCBDAB")
                .as_bytes();
            let b = params
                .get("b")
                .and_then(|v| v.as_str())
                .unwrap_or("BDCABA")
                .as_bytes();
            let code = vec![
                "if a[i-1] == b[j-1]: dp[i][j] = dp[i-1][j-1] + 1".into(),
                "else: dp[i][j] = max(dp[i-1][j], dp[i][j-1])".into(),
            ];
            let (m, n) = (a.len().min(10), b.len().min(10));
            let mut dp = vec![vec![0usize; n + 1]; m + 1];
            for i in 1..=m {
                for j in 1..=n {
                    dp[i][j] = if a[i - 1] == b[j - 1] {
                        dp[i - 1][j - 1] + 1
                    } else {
                        dp[i - 1][j].max(dp[i][j - 1])
                    };
                }
                let row_f: Vec<f64> = dp[i].iter().map(|&v| v as f64).collect();
                let row_s: Vec<String> = dp[i].iter().map(|v| v.to_string()).collect();
                push(
                    format!("LCS row i={i} ('{}')", a[i - 1] as char),
                    row_f,
                    vec![n],
                    Some(0),
                    vec![
                        ("i".into(), i.to_string()),
                        ("best".into(), dp[i][n].to_string()),
                    ],
                    vec![],
                    row_s,
                );
            }
            (steps, code)
        }
        _ => {
            // bubble_sort default
            let code = vec![
                "for pass from 0 to n - 2:".into(),
                "  for j from 0 to n - pass - 2:".into(),
                "    if arr[j] > arr[j + 1]: swap arr[j], arr[j + 1]".into(),
            ];
            push(
                "Initial array".into(),
                arr.clone(),
                vec![],
                Some(0),
                vec![],
                vec![],
                vec![],
            );
            let n = arr.len();
            let mut sorted_by_step: Vec<(usize, Vec<usize>)> = Vec::new();
            let mut next_step_idx = 1usize;
            for i in 0..n {
                let mut swapped = false;
                for j in 0..n.saturating_sub(1 + i) {
                    if arr[j] > arr[j + 1] {
                        arr.swap(j, j + 1);
                        swapped = true;
                        push(
                            format!("Swap index {j} and {}", j + 1),
                            arr.clone(),
                            vec![j, j + 1],
                            Some(2),
                            vec![("pass".into(), i.to_string()), ("j".into(), j.to_string())],
                            vec![],
                            vec![],
                        );
                        if i > 0 {
                            sorted_by_step
                                .push((next_step_idx, (n.saturating_sub(i)..n).collect()));
                        }
                        next_step_idx += 1;
                    }
                }
                if !swapped {
                    break;
                }
            }
            push("Sorted".into(), arr, vec![], None, vec![], vec![], vec![]);
            for (idx, sorted) in sorted_by_step {
                if let Some(step) = steps.get_mut(idx) {
                    step.sorted = sorted;
                }
            }
            if let Some(last) = steps.last_mut() {
                last.sorted = (0..n).collect();
            }
            (steps, code)
        }
    }
}

fn parse_chart_preset(raw: &str, doc_dir: Option<&Path>) -> Result<ParsedVizSpec, String> {
    let mut preset_id = String::new();
    let mut title = String::new();
    let mut params = Value::Object(serde_json::Map::new());

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("preset:") {
            preset_id = rest.trim().to_string();
        } else if let Some(rest) = trimmed.strip_prefix("title:") {
            title = rest.trim().trim_matches('"').to_string();
        } else if let Some(rest) = trimmed.strip_prefix("params:")
            && let Ok(val) = serde_json::from_str::<Value>(rest.trim())
        {
            params = val;
        }
    }
    if preset_id.is_empty() {
        return Err("Chart block requires a preset id.".to_string());
    }
    let display_title = if title.is_empty() {
        preset_id.clone()
    } else {
        title
    };
    build_plot_preset(&display_title, &preset_id, &params, doc_dir)
}
