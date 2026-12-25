use crate::game::Game;

pub fn png(game: Game) -> &'static [u8] {
    match game {
        Game::Iw3 => include_bytes!("../../assets/iw3_icon.png"),
        Game::Iw4 => include_bytes!("../../assets/iw4_icon.png"),
        Game::Iw5 => include_bytes!("../../assets/iw5_icon.png"),
        Game::Iw6 => include_bytes!("../../assets/iw6_icon.png"),
        Game::Iw7 => include_bytes!("../../assets/iw7_icon.png"),
        Game::Iw8 => include_bytes!("../../assets/iw8_icon.png"),
        Game::Iw9 => include_bytes!("../../assets/iw9_icon.png"),
        Game::Jup => include_bytes!("../../assets/jup_icon.png"),
        Game::T7 => include_bytes!("../../assets/t7_icon.png"),
        Game::T9 => include_bytes!("../../assets/t9_icon.png"),
        Game::T10 => include_bytes!("../../assets/t10_icon.png"),
        Game::Sat => include_bytes!("../../assets/sat_icon.png"),
        Game::S1 => include_bytes!("../../assets/s1_icon.png"),
        Game::S2 => include_bytes!("../../assets/s2_icon.png"),
        Game::S4 => include_bytes!("../../assets/s4_icon.png"),
        Game::H1 => include_bytes!("../../assets/h1_icon.png"),
        Game::H2 => include_bytes!("../../assets/h2_icon.png"),
    }
}

pub fn is_white(game: Game) -> bool {
    matches!(game, Game::Iw6 | Game::Iw8 | Game::Iw9 | Game::Jup)
}
