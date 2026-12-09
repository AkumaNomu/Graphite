# GPUI Parity Fixtures

Normalized fixture expectations and parity test references for:
- `examples/blueprint-vault`
- `examples/polebook`
- `examples/example.mdx`

Tests in `src-gpui/tests/` (`data_compat.rs`, `cli_compat.rs`, `workflow_parity.rs`) and unit tests in `src-gpui/src/{atlas,typeset,settings}/tests.rs` copy fixtures into isolated temporary directories before execution so checked-in samples are never modified.
