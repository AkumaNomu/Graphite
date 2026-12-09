use graphite_core::vault::VaultResource;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardFamily {
    Page,
    Component,
    DesignCollection,
    Asset,
    Relationship,
    Generic,
}

pub fn classify_card_family(resource: &VaultResource) -> CardFamily {
    match resource.kind.as_str() {
        "page" => CardFamily::Page,
        "component" => CardFamily::Component,
        "token" | "theme" | "tokens" => CardFamily::DesignCollection,
        "asset" => CardFamily::Asset,
        "relationship" => CardFamily::Relationship,
        _ => CardFamily::Generic,
    }
}
