import json
from pathlib import Path


def main() -> None:
    out_dir = Path("generated-agent-artifacts")
    out_dir.mkdir(parents=True, exist_ok=True)

    trace = {
        "schemaVersion": 1,
        "origin": "authored_demonstration",
        "algorithmId": "agent.demo.swap",
        "title": "Two-Element Swap Demonstration",
        "pseudocode": [
            {"id": "p1", "text": "compare arr[0] and arr[1]", "indent": 0},
            {"id": "p2", "text": "swap arr[0], arr[1]", "indent": 0},
        ],
        "events": [
            {
                "index": 0,
                "kind": "compare",
                "lineId": "p1",
                "explanation": "Compare 9 and 3: 9 > 3.",
                "snapshot": {
                    "array": {
                        "values": [9, 3],
                        "activeIndices": [],
                        "compareIndices": [0, 1],
                        "swapIndices": [],
                        "sortedIndices": [],
                    },
                    "variables": {"i": 0, "j": 1},
                    "counters": {
                        "comparisons": 1,
                        "swaps": 0,
                        "reads": 2,
                        "writes": 0,
                        "visits": 0,
                        "relaxations": 0,
                        "cellsUpdated": 0,
                        "stepCount": 1,
                    },
                },
            },
            {
                "index": 1,
                "kind": "swap",
                "lineId": "p2",
                "explanation": "Swap indices 0 and 1 so array becomes [3, 9].",
                "snapshot": {
                    "array": {
                        "values": [3, 9],
                        "activeIndices": [],
                        "compareIndices": [],
                        "swapIndices": [0, 1],
                        "sortedIndices": [0, 1],
                    },
                    "variables": {"done": True},
                    "counters": {
                        "comparisons": 1,
                        "swaps": 1,
                        "reads": 2,
                        "writes": 2,
                        "visits": 0,
                        "relaxations": 0,
                        "cellsUpdated": 0,
                        "stepCount": 2,
                    },
                },
            },
        ],
        "truncated": False,
        "warnings": [],
        "finalSummary": "Sorted [3, 9] in 2 authored steps",
    }

    trace_path = out_dir / "swap-demo.trace.json"
    trace_path.write_text(json.dumps(trace, indent=2), encoding="utf-8")
    print(f"Generated {trace_path}")
    print(f"Validate with: graphite-cli validate {trace_path}")
    print(f"Send with:     graphite-cli send {trace_path}")


if __name__ == "__main__":
    main()
