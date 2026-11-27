param(
  [string]$OutDir = ".\generated-agent-artifacts"
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$diagram = @{
  schemaVersion = 1
  id = "imported.sample.pipeline"
  revision = 1
  name = "Agent Telemetry Pipeline"
  family = "architecture"
  orientation = "LR"
  layout = @{ snapToGrid = $true; gridSize = 20 }
  nodes = @(
    @{ id = "n1"; label = "Agent Script"; shape = "rounded"; x = 80; y = 100; width = 140; height = 50 },
    @{ id = "n2"; label = "graphite-cli"; shape = "rectangle"; x = 280; y = 100; width = 140; height = 50 },
    @{ id = "n3"; label = "Graphite Inbox"; shape = "cylinder"; x = 480; y = 100; width = 150; height = 54 }
  )
  edges = @(
    @{ id = "e1"; sourceId = "n1"; targetId = "n2"; label = "JSON"; directed = $true; dashed = $false },
    @{ id = "e2"; sourceId = "n2"; targetId = "n3"; label = "IPC Stage"; directed = $true; dashed = $false }
  )
  groups = @()
}

$diagPath = Join-Path $OutDir "pipeline.diagram.json"
$diagram | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 $diagPath
Write-Host "Generated $diagPath"
Write-Host "Validate with: graphite-cli validate $diagPath"
Write-Host "Send with:     graphite-cli send $diagPath"
