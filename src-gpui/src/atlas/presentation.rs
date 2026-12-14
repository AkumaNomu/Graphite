use graphite_core::vault::VaultResource;
use serde::{Deserialize, Serialize};

use crate::atlas::skills::is_skill_resource;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AtlasLens {
    All,
    Overview,
    Pages,
    Navigation,
    Composition,
    Behavior,
    Components,
    Design,
    Architecture,
    Documentation,
    Tokens,
    Assets,
    Data,
    Requirements,
    Skills,
}

impl AtlasLens {
    pub const ALL: [AtlasLens; 15] = [
        Self::All,
        Self::Overview,
        Self::Pages,
        Self::Navigation,
        Self::Composition,
        Self::Behavior,
        Self::Components,
        Self::Design,
        Self::Architecture,
        Self::Documentation,
        Self::Tokens,
        Self::Assets,
        Self::Data,
        Self::Requirements,
        Self::Skills,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Overview => "Overview",
            Self::Pages => "Pages",
            Self::Navigation => "Navigation",
            Self::Composition => "Composition",
            Self::Behavior => "Behavior",
            Self::Components => "Components",
            Self::Design => "Design",
            Self::Architecture => "Architecture",
            Self::Documentation => "Docs",
            Self::Tokens => "Tokens",
            Self::Assets => "Assets",
            Self::Data => "Data",
            Self::Requirements => "Reqs",
            Self::Skills => "Skills",
        }
    }

    pub fn palette_id(self) -> &'static str {
        match self {
            Self::All => "lens:all",
            Self::Overview => "lens:overview",
            Self::Pages => "lens:pages",
            Self::Navigation => "lens:navigation",
            Self::Composition => "lens:composition",
            Self::Behavior => "lens:behavior",
            Self::Components => "lens:components",
            Self::Design => "lens:design",
            Self::Architecture => "lens:architecture",
            Self::Documentation => "lens:documentation",
            Self::Tokens => "lens:tokens",
            Self::Assets => "lens:assets",
            Self::Data => "lens:data",
            Self::Requirements => "lens:requirements",
            Self::Skills => "lens:skills",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticZoomTier {
    Overview,
    Standard,
    Detail,
}

/// Derives semantic zoom tier from projected card width in screen pixels.
pub fn semantic_zoom_tier(zoom: f32, card_width: f32) -> SemanticZoomTier {
    let projected = card_width * zoom;
    if projected < 140.0 {
        SemanticZoomTier::Overview
    } else if projected < 240.0 {
        SemanticZoomTier::Standard
    } else {
        SemanticZoomTier::Detail
    }
}

pub fn kind_matches_lens(kind: &str, lens: AtlasLens) -> bool {
    match lens {
        AtlasLens::All | AtlasLens::Overview => {
            !matches!(kind, "token" | "tokenCollection" | "theme" | "tokens")
        }
        AtlasLens::Pages | AtlasLens::Navigation => matches!(kind, "page" | "flow"),
        AtlasLens::Composition => matches!(
            kind,
            "page" | "component" | "instance" | "layout" | "section"
        ),
        AtlasLens::Behavior => matches!(kind, "page" | "flow" | "state" | "relationship"),
        AtlasLens::Components => matches!(kind, "component" | "instance"),
        AtlasLens::Design => {
            matches!(kind, "token" | "tokenCollection" | "theme" | "tokens")
        }
        AtlasLens::Tokens => {
            matches!(kind, "token" | "tokenCollection" | "theme" | "tokens")
        }
        AtlasLens::Architecture => {
            matches!(
                kind,
                "page" | "module" | "layout" | "component" | "model" | "endpoint"
            )
        }
        AtlasLens::Documentation | AtlasLens::Skills => kind == "documentation",
        AtlasLens::Assets => kind == "asset",
        AtlasLens::Data => matches!(kind, "data" | "model" | "endpoint"),
        AtlasLens::Requirements => matches!(kind, "requirement" | "page"),
    }
}

pub fn resource_matches_lens(resource: &VaultResource, lens: AtlasLens) -> bool {
    match lens {
        AtlasLens::Skills => is_skill_resource(resource),
        AtlasLens::Documentation => {
            resource.kind == "documentation" && !is_skill_resource(resource)
        }
        _ => kind_matches_lens(&resource.kind, lens),
    }
}
