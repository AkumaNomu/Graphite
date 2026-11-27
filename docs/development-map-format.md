# Development map import

Graphite imports UTF-8, human-readable `.atlas` JSON files through the command palette. Imports create a separate document; they do not synchronize or overwrite an existing map. Keep the original file so it can be reviewed and imported again. Files are limited to 2 MiB, 1,000 entities, and 2,500 relationships.

Coding agents can produce the following format. Entity and interaction IDs must be stable and unique within their respective scope, and connection endpoints must name existing entities. An invalid interaction reference is downgraded to its entity with an import warning. Source references are descriptive; Graphite does not execute them.

```json
{
  "format": "graphite.atlas",
  "formatVersion": 1,
  "metadata": {
    "schemaVersion": 1,
    "id": "example.app",
    "name": "Example app",
    "kind": "atlas",
    "presetId": "app-map"
  },
  "content": {
    "entities": [
      {
        "id": "home",
        "type": "screen",
        "label": "Home",
        "subtitle": "/",
        "sourceRef": { "kind": "file", "target": "app/page.tsx" },
        "ports": [
          {
            "id": "open_settings",
            "label": "Settings",
            "kind": "action",
            "side": "right"
          }
        ],
        "x": 100,
        "y": 100
      },
      {
        "id": "settings",
        "type": "page",
        "label": "Settings",
        "subtitle": "/settings",
        "x": 480,
        "y": 100
      }
    ],
    "relationships": [
      {
        "id": "home_settings",
        "source": { "entityId": "home", "portId": "open_settings" },
        "target": { "entityId": "settings" },
        "type": "navigates to",
        "directed": true
      }
    ],
    "blocks": [],
    "groups": []
  },
  "presentation": {
    "activeView": "canvas",
    "layout": { "showGrid": true, "snapToGrid": false, "gridSize": 20 }
  }
}
```

Supported source reference kinds are `file`, `url`, `symbol`, and `timestamp`; `target` is a string and `label` is optional. Routes may be placed in `subtitle`; Markdown notes use `description`; scalar metadata belongs in `properties`. A screen's interactions use `ports`. Existing Atlas fields remain supported. Missing positions trigger automatic layout. Import normalization can discard unsupported fields, so do not use it as a lossless synchronization protocol. Incremental updates, conflict handling, repository identity, and symbol or line-specific editor navigation are not yet implemented.
