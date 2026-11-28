use deacoudre_domain::PlayerColor;
use rspigot_plugin::BlockType;

pub const fn concrete(color: PlayerColor) -> BlockType {
    match color {
        PlayerColor::White => BlockType::WhiteConcrete,
        PlayerColor::Orange => BlockType::OrangeConcrete,
        PlayerColor::Magenta => BlockType::MagentaConcrete,
        PlayerColor::Yellow => BlockType::YellowConcrete,
        PlayerColor::Lime => BlockType::LimeConcrete,
        PlayerColor::Pink => BlockType::PinkConcrete,
        PlayerColor::Gray => BlockType::GrayConcrete,
        PlayerColor::LightGray => BlockType::LightGrayConcrete,
        PlayerColor::Purple => BlockType::PurpleConcrete,
        PlayerColor::Brown => BlockType::BrownConcrete,
        PlayerColor::Green => BlockType::GreenConcrete,
        PlayerColor::Red => BlockType::RedConcrete,
        PlayerColor::Black => BlockType::BlackConcrete,
    }
}

pub const fn chat_code(color: PlayerColor) -> &'static str {
    match color {
        PlayerColor::White => "§f",
        PlayerColor::Orange => "§6",
        PlayerColor::Magenta => "§d",
        PlayerColor::Yellow => "§e",
        PlayerColor::Lime => "§a",
        PlayerColor::Pink => "§d",
        PlayerColor::Gray => "§8",
        PlayerColor::LightGray => "§7",
        PlayerColor::Purple => "§5",
        PlayerColor::Brown => "§6",
        PlayerColor::Green => "§2",
        PlayerColor::Red => "§c",
        PlayerColor::Black => "§0",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_color_maps_to_a_distinct_concrete() {
        let blocks: HashSet<BlockType> = PlayerColor::ALL.iter().map(|c| concrete(*c)).collect();
        assert_eq!(blocks.len(), PlayerColor::ALL.len());
    }

    #[test]
    fn the_concrete_keys_are_named_after_the_color() {
        assert_eq!(
            concrete(PlayerColor::LightGray).key(),
            "minecraft:light_gray_concrete"
        );
        assert_eq!(concrete(PlayerColor::Red).key(), "minecraft:red_concrete");
        assert_eq!(concrete(PlayerColor::Lime).key(), "minecraft:lime_concrete");
        assert_eq!(
            concrete(PlayerColor::Black).key(),
            "minecraft:black_concrete"
        );
    }

    #[test]
    fn no_color_is_water_like() {
        for color in PlayerColor::ALL {
            let key = concrete(color).key();
            assert!(!key.contains("blue") && !key.contains("cyan"), "{key}");
        }
    }

    #[test]
    fn every_color_has_a_chat_code() {
        for color in PlayerColor::ALL {
            assert!(chat_code(color).starts_with('§'));
        }
    }
}
