#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Game {
    Iw3,
    Iw4,
    Iw5,
    Iw6,
    Iw7,
    Iw8,
    Iw9,
    Jup,
    T7,
    T9,
    T10,
    Sat,
    S1,
    S2,
    S4,
    H1,
    H2,
}

pub struct GameInfo {
    pub name: &'static str,
    pub label: &'static str,
    pub title: &'static str,
    pub steam_folder: Option<&'static str>,
    pub builds_zones: bool,
    pub dumps_maps: bool,
    pub converts_to: &'static [Game],
    pub stores_zones_in_casc: bool,
    pub available: bool,
}

impl Game {
    pub const ALL: [Game; 17] = [
        Game::Iw3,
        Game::Iw4,
        Game::Iw5,
        Game::Iw6,
        Game::Iw7,
        Game::Iw8,
        Game::Iw9,
        Game::Jup,
        Game::S1,
        Game::S2,
        Game::S4,
        Game::T7,
        Game::T9,
        Game::T10,
        Game::Sat,
        Game::H1,
        Game::H2,
    ];

    pub const fn info(self) -> &'static GameInfo {
        match self {
            Game::Iw3 => &GameInfo {
                name: "iw3",
                label: "IW3",
                title: "Call of Duty 4 - Modern Warfare (IW3)",
                steam_folder: Some("Call of Duty 4"),
                builds_zones: false,
                dumps_maps: false,
                converts_to: &[Game::H1, Game::Iw6, Game::Iw7],
                stores_zones_in_casc: false,
                available: true,
            },
            Game::Iw4 => &GameInfo {
                name: "iw4",
                label: "IW4",
                title: "Call of Duty - Modern Warfare 2 (IW4)",
                steam_folder: Some("Call of Duty Modern Warfare 2"),
                builds_zones: false,
                dumps_maps: false,
                converts_to: &[Game::H1, Game::Iw6, Game::Iw7],
                stores_zones_in_casc: false,
                available: true,
            },
            Game::Iw5 => &GameInfo {
                name: "iw5",
                label: "IW5",
                title: "Call of Duty - Modern Warfare 3 (IW5)",
                steam_folder: Some("Call of Duty Modern Warfare 3"),
                builds_zones: false,
                dumps_maps: false,
                converts_to: &[Game::H1, Game::Iw6, Game::Iw7],
                stores_zones_in_casc: false,
                available: true,
            },
            Game::Iw6 => &GameInfo {
                name: "iw6",
                label: "IW6",
                title: "Call of Duty - Ghosts (IW6)",
                steam_folder: Some("Call of Duty Ghosts"),
                builds_zones: true,
                dumps_maps: true,
                converts_to: &[Game::H1],
                stores_zones_in_casc: false,
                available: true,
            },
            Game::Iw7 => &GameInfo {
                name: "iw7",
                label: "IW7",
                title: "Call of Duty - Infinite Warfare (IW7)",
                steam_folder: Some("Call of Duty - Infinite Warfare"),
                builds_zones: true,
                dumps_maps: false,
                converts_to: &[Game::H1, Game::Iw8],
                stores_zones_in_casc: false,
                available: true,
            },
            Game::Iw8 => &GameInfo {
                name: "iw8",
                label: "IW8",
                title: "Call of Duty - Modern Warfare 2019 (IW8)",
                steam_folder: None,
                builds_zones: true,
                dumps_maps: false,
                converts_to: &[Game::Iw7, Game::Iw9],
                stores_zones_in_casc: true,
                available: true,
            },
            Game::Iw9 => &GameInfo {
                name: "iw9",
                label: "IW9",
                title: "Call of Duty - Modern Warfare II (IW9)",
                steam_folder: None,
                builds_zones: true,
                dumps_maps: false,
                converts_to: &[Game::Jup],
                stores_zones_in_casc: true,
                available: true,
            },
            Game::Jup => &GameInfo {
                name: "jup",
                label: "JUP",
                title: "Call of Duty - Modern Warfare III (JUP)",
                steam_folder: None,
                builds_zones: true,
                dumps_maps: false,
                converts_to: &[Game::T10, Game::Sat],
                stores_zones_in_casc: true,
                available: true,
            },
            Game::T7 => &GameInfo {
                name: "t7",
                label: "T7",
                title: "Call of Duty - Black Ops III (T7)",
                steam_folder: Some("Call of Duty Black Ops III"),
                builds_zones: false,
                dumps_maps: false,
                converts_to: &[Game::Iw7],
                stores_zones_in_casc: false,
                available: true,
            },
            Game::T9 => &GameInfo {
                name: "t9",
                label: "T9",
                title: "Call of Duty - Black Ops Cold War (T9)",
                steam_folder: None,
                builds_zones: true,
                dumps_maps: false,
                converts_to: &[Game::Iw8],
                stores_zones_in_casc: true,
                available: true,
            },
            Game::T10 => &GameInfo {
                name: "t10",
                label: "T10",
                title: "Call of Duty - Black Ops 6 (T10)",
                steam_folder: None,
                builds_zones: true,
                dumps_maps: false,
                converts_to: &[Game::Sat],
                stores_zones_in_casc: true,
                available: true,
            },
            Game::Sat => &GameInfo {
                name: "sat",
                label: "SAT",
                title: "Call of Duty - Black Ops 7 (SAT)",
                steam_folder: None,
                builds_zones: true,
                dumps_maps: false,
                converts_to: &[],
                stores_zones_in_casc: true,
                available: true,
            },
            Game::S1 => &GameInfo {
                name: "s1",
                label: "S1",
                title: "Call of Duty - Advanced Warfare (S1)",
                steam_folder: Some("Call of Duty Advanced Warfare"),
                builds_zones: true,
                dumps_maps: true,
                converts_to: &[Game::H1, Game::H2, Game::S2],
                stores_zones_in_casc: false,
                available: true,
            },
            Game::S2 => &GameInfo {
                name: "s2",
                label: "S2",
                title: "Call of Duty - WWII (S2)",
                steam_folder: Some("Call of Duty WWII"),
                builds_zones: true,
                dumps_maps: false,
                converts_to: &[Game::H1],
                stores_zones_in_casc: false,
                available: true,
            },
            Game::S4 => &GameInfo {
                name: "s4",
                label: "S4",
                title: "Call of Duty - Vanguard (S4)",
                steam_folder: None,
                builds_zones: true,
                dumps_maps: false,
                converts_to: &[Game::Iw8],
                stores_zones_in_casc: true,
                available: true,
            },
            Game::H1 => &GameInfo {
                name: "h1",
                label: "H1",
                title: "Call of Duty - Modern Warfare Remastered (H1)",
                steam_folder: Some("Call of Duty Modern Warfare Remastered"),
                builds_zones: true,
                dumps_maps: true,
                converts_to: &[Game::H2, Game::S2, Game::Iw7],
                stores_zones_in_casc: false,
                available: true,
            },
            Game::H2 => &GameInfo {
                name: "h2",
                label: "H2",
                title: "Call of Duty - Modern Warfare 2 Campaign Remastered (H2)",
                steam_folder: Some("Call of Duty Modern Warfare 2 Campaign Remastered"),
                builds_zones: true,
                dumps_maps: true,
                converts_to: &[Game::H1],
                stores_zones_in_casc: true,
                available: true,
            },
        }
    }

    pub fn name(self) -> &'static str {
        self.info().name
    }

    pub fn label(self) -> &'static str {
        self.info().label
    }

    pub fn from_name(name: &str) -> Option<Game> {
        Game::ALL
            .into_iter()
            .find(|game| game.name().eq_ignore_ascii_case(name))
    }

    pub fn available() -> impl Iterator<Item = Game> {
        Game::ALL.into_iter().filter(|game| game.info().available)
    }

    pub fn chain(self, target: Game) -> &'static [Game] {
        match (self, target) {
            (Game::Iw3, Game::H1 | Game::Iw6 | Game::Iw7) => &[Game::Iw4, Game::Iw5],
            (Game::Iw4, Game::H1 | Game::Iw6 | Game::Iw7) => &[Game::Iw5],
            _ => &[],
        }
    }

    pub fn relay(self, target: Game) -> Option<Game> {
        match (self, target) {
            (Game::S1, Game::S2) => Some(Game::H1),
            (Game::Jup, Game::Sat) => Some(Game::T10),
            _ => None,
        }
    }

    pub fn requires_relay(self, target: Game) -> bool {
        matches!((self, target), (Game::Jup, Game::Sat))
    }

    pub fn has_item_zone_folders(self) -> bool {
        self == Game::T7
    }

    pub fn builds_transient_zones(self) -> bool {
        matches!(self, Game::H1)
    }

    pub fn uses_usermaps(self) -> bool {
        matches!(self, Game::H1 | Game::S2 | Game::Iw7) || self.builds_only_into_usermaps()
    }

    pub fn builds_only_into_usermaps(self) -> bool {
        self.keeps_map_info_in_load_zone()
    }

    pub fn keeps_map_info_in_load_zone(self) -> bool {
        matches!(self, Game::Iw9 | Game::Jup | Game::T10 | Game::Sat)
    }

    pub fn load_zone_companions(self) -> &'static [&'static str] {
        match self {
            Game::Iw9 | Game::Jup => &["techsets_", "eng_", "ww_"],
            Game::T10 | Game::Sat => &["techsets_", "eng_", "ens_", "ww_"],
            _ => &[],
        }
    }

    pub fn workshop_app(self) -> Option<&'static str> {
        match self {
            Game::T7 => Some("311210"),
            _ => None,
        }
    }

    pub fn export_targets(self) -> impl Iterator<Item = Game> {
        std::iter::once(self).chain(self.info().converts_to.iter().copied())
    }
}
