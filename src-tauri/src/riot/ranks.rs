/// Competitive tier number → display name (Episode 5+ tier table).
pub fn tier_name(tier: i64) -> &'static str {
    const NAMES: [&str; 28] = [
        "Unranked", "Unused1", "Unused2",
        "Iron 1", "Iron 2", "Iron 3",
        "Bronze 1", "Bronze 2", "Bronze 3",
        "Silver 1", "Silver 2", "Silver 3",
        "Gold 1", "Gold 2", "Gold 3",
        "Platinum 1", "Platinum 2", "Platinum 3",
        "Diamond 1", "Diamond 2", "Diamond 3",
        "Ascendant 1", "Ascendant 2", "Ascendant 3",
        "Immortal 1", "Immortal 2", "Immortal 3",
        "Radiant",
    ];
    usize::try_from(tier).ok().and_then(|i| NAMES.get(i)).copied().unwrap_or("Unknown")
}
