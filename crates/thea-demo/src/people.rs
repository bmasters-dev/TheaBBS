//! Who is on Cloud Nine: the admin, the demo's own member, and the
//! regulars, lurkers and newcomers a board collects in half a year.

use crate::words::Topic;

/// What a member is to the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Skywatcher: runs the board.
    Admin,
    /// Visitor: the account people trying the demo sign in with.
    Demo,
    Member,
    /// Joined in the last days, still waiting for approval.
    Waiting,
    /// Their profile was hidden after reports.
    Hidden,
}

/// One member as written here.
#[derive(Debug, Clone)]
pub struct Spec {
    pub username: &'static str,
    pub real_name: &'static str,
    pub location: &'static str,
    pub about: &'static str,
    pub role: Role,
    /// Days ago they joined.
    pub joined: i64,
    /// How busy they are, about 0.1 (a lurker) to 3 (never leaves).
    pub weight: f64,
    /// The template they end up on.
    pub template: &'static str,
    /// Their own flags, besides the template's.
    pub flags: &'static [&'static str],
    /// The forum they like best.
    pub likes: Topic,
}

pub const ADMIN: &str = "Skywatcher";
pub const DEMO: &str = "Visitor";
/// The password of both well-known accounts.
pub const PASSWORD: &str = "cloud nine demo";

/// Templates the demo makes besides the starter's.
pub const REGULAR: &str = "regular";
pub const VIP: &str = "vip";
pub const NEW: &str = "new member";

// One row of the roster table below, in the order of its columns.
#[allow(clippy::too_many_arguments)]
const fn m(
    username: &'static str,
    real_name: &'static str,
    location: &'static str,
    about: &'static str,
    joined: i64,
    weight: f64,
    template: &'static str,
    flags: &'static [&'static str],
    likes: Topic,
) -> Spec {
    Spec {
        username,
        real_name,
        location,
        about,
        role: Role::Member,
        joined,
        weight,
        template,
        flags,
        likes,
    }
}

pub fn roster() -> Vec<Spec> {
    use Topic::*;
    let mut v = vec![
        Spec {
            role: Role::Admin,
            ..m(
                ADMIN,
                "Robin Hale",
                "Somewhere above the clouds",
                "Runs Cloud Nine. Mostly harmless, often outside looking up.",
                183,
                2.6,
                "",
                &[],
                Skies,
            )
        },
        Spec {
            role: Role::Demo,
            ..m(
                DEMO,
                "Demo Visitor",
                "Just passing through",
                "The account for trying Cloud Nine. Be kind to it; everyone shares it.",
                121,
                0.9,
                REGULAR,
                &["games"],
                General,
            )
        },
        m(
            "Nimbus",
            "Nora Whitfield",
            "Duluth, Minnesota",
            "Counts clouds for a living. Not really, but I'd like to.",
            180,
            2.8,
            VIP,
            &["games", "coadmin"],
            Skies,
        ),
        m(
            "CirrusFan",
            "Dale Okafor",
            "Tucson, Arizona",
            "Desert skies are the best skies, fight me (politely).",
            176,
            1.6,
            REGULAR,
            &["games"],
            Skies,
        ),
        m(
            "PixelPetra",
            "Petra Lindqvist",
            "Portland, Oregon",
            "I draw small things with big pixels.",
            174,
            2.2,
            VIP,
            &["games"],
            Pixels,
        ),
        m(
            "BasslineBen",
            "Ben Castillo",
            "Austin, Texas",
            "Bass player, tracker fan, coffee enthusiast.",
            171,
            2.0,
            VIP,
            &[],
            Music,
        ),
        m(
            "ModemMarge",
            "Margaret Doyle",
            "Scranton, Pennsylvania",
            "Ran a board on two phone lines in 1994. Still hear the handshake in my sleep.",
            169,
            2.4,
            REGULAR,
            &["games", "coadmin"],
            Tech,
        ),
        m(
            "Thunderhead",
            "Wes Calloway",
            "Oklahoma City, Oklahoma",
            "Storm chaser on weekends, spreadsheet wrangler on weekdays.",
            165,
            1.4,
            REGULAR,
            &[],
            Skies,
        ),
        m(
            "Daydreamer",
            "Ivy Moreau",
            "Burlington, Vermont",
            "Mostly here for the chat and the pictures.",
            160,
            1.1,
            REGULAR,
            &["games"],
            General,
        ),
        m(
            "LoFiLuna",
            "Luna Reyes",
            "San Diego, California",
            "Beats to fold laundry to.",
            158,
            1.8,
            REGULAR,
            &["trusted_uploader"],
            Music,
        ),
        m(
            "RetroRalph",
            "Ralph Bauer",
            "Milwaukee, Wisconsin",
            "Collector of beige boxes and the cables nobody else kept.",
            152,
            1.3,
            REGULAR,
            &["games"],
            Tech,
        ),
        m(
            "KiteFlyer",
            "Sam Achebe",
            "Chicago, Illinois",
            "If it's windy, I'm out. If it isn't, I'm here.",
            149,
            0.8,
            REGULAR,
            &[],
            Skies,
        ),
        m(
            "Altostratus",
            "Grace Kim",
            "Seattle, Washington",
            "Gray skies are a kind of blue, honestly.",
            144,
            1.0,
            REGULAR,
            &["games"],
            Skies,
        ),
        m(
            "ChiptuneCharlie",
            "Charlie Novak",
            "Pittsburgh, Pennsylvania",
            "Four channels are plenty.",
            140,
            1.5,
            REGULAR,
            &["games", "beta_tester"],
            Music,
        ),
        m(
            "SwapQueen",
            "Denise Harper",
            "Columbus, Ohio",
            "Will trade you a mug for almost anything.",
            137,
            1.2,
            REGULAR,
            &[],
            Swap,
        ),
        m(
            "Breezy",
            "Jamal Wright",
            "Charleston, South Carolina",
            "Porch sitter, sky watcher, sweet tea drinker.",
            131,
            0.9,
            REGULAR,
            &["games"],
            General,
        ),
        m(
            "TeaAndToast",
            "Agnes Pemberton",
            "Providence, Rhode Island",
            "Retired librarian. I will alphabetize your files.",
            126,
            1.0,
            REGULAR,
            &[],
            General,
        ),
        m(
            "VaporWave",
            "Kenji Mori",
            "Los Angeles, California",
            "Glossy everything. Bring back the bubbles.",
            118,
            1.3,
            REGULAR,
            &["games"],
            Pixels,
        ),
        m(
            "MistyMorning",
            "Clara Benson",
            "Asheville, North Carolina",
            "Fog in the valley, tea in the cup.",
            112,
            0.7,
            REGULAR,
            &[],
            Skies,
        ),
        m(
            "Overclocked",
            "Raj Patel",
            "Raleigh, North Carolina",
            "My computer is faster than yours and louder too.",
            104,
            1.4,
            REGULAR,
            &["beta_tester"],
            Tech,
        ),
        m(
            "Stargazer42",
            "Owen Fletcher",
            "Flagstaff, Arizona",
            "Clouds by day, stars by night.",
            97,
            0.9,
            NEW,
            &["games"],
            Skies,
        ),
        m(
            "Driftwood",
            "Hank Sullivan",
            "Cape Cod, Massachusetts",
            "Beachcomber. Sends postcards, never stamps.",
            90,
            0.5,
            NEW,
            &[],
            Swap,
        ),
        m(
            "Rainbow_Rae",
            "Rae Thompson",
            "Boulder, Colorado",
            "Chasing the end of it, one storm at a time.",
            83,
            1.0,
            NEW,
            &["games"],
            Pixels,
        ),
        m(
            "SynthSister",
            "Mia Kowalski",
            "Detroit, Michigan",
            "Analog warmth, digital patience.",
            77,
            1.2,
            VIP,
            &[],
            Music,
        ),
        m(
            "Contrail",
            "Victor Alvarez",
            "Albuquerque, New Mexico",
            "Pilot, plane spotter, maker of long white lines.",
            70,
            0.6,
            NEW,
            &[],
            Skies,
        ),
        m(
            "PaperPlane",
            "Lily Chen",
            "Sacramento, California",
            "Folding things since 1998.",
            61,
            0.8,
            NEW,
            &["games"],
            Pixels,
        ),
        m(
            "BigGus",
            "Gus Halvorsen",
            "Fargo, North Dakota",
            "Snow is just a cloud that gave up. Respect it anyway.",
            54,
            0.6,
            NEW,
            &[],
            General,
        ),
        m(
            "BitBucket",
            "Tom Reilly",
            "Boston, Massachusetts",
            "Where your bytes go to rest.",
            45,
            1.0,
            NEW,
            &["games"],
            Tech,
        ),
        m(
            "Halo",
            "Sofia Rossi",
            "New Haven, Connecticut",
            "Rings around the sun make me drop everything.",
            38,
            0.7,
            NEW,
            &[],
            Skies,
        ),
        m(
            "JoystickJim",
            "Jim Parker",
            "Kansas City, Missouri",
            "Two buttons were enough for anybody.",
            30,
            0.9,
            NEW,
            &["games"],
            Swap,
        ),
        m(
            "Windchime",
            "Harriet Lowe",
            "Savannah, Georgia",
            "Small sounds, big porch.",
            21,
            0.5,
            NEW,
            &[],
            Music,
        ),
        m(
            "Puddlejumper",
            "Theo Grant",
            "Eugene, Oregon",
            "New here. Waved at everyone already.",
            12,
            0.6,
            NEW,
            &["games"],
            General,
        ),
    ];
    v.push(Spec {
        role: Role::Hidden,
        ..m(
            "BargainBarry",
            "Barry",
            "Everywhere!!!",
            "CHEAP MODEMS cheap cables cheap everything!!! Write to me for the best deals on the whole internet!!!",
            16,
            0.3,
            NEW,
            &[],
            Swap,
        )
    });
    for (u, r, l, a, d) in [
        (
            "Glimmer",
            "Noor Haddad",
            "Ann Arbor, Michigan",
            "Found you through a friend. Hello!",
            3,
        ),
        (
            "Fogbound",
            "Eli Brooks",
            "San Francisco, California",
            "Karl the Fog sent me.",
            1,
        ),
    ] {
        v.push(Spec {
            role: Role::Waiting,
            ..m(u, r, l, a, d, 0.3, "restricted", &[], Skies)
        });
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames_are_unique_and_valid() {
        let r = roster();
        let mut seen = std::collections::HashSet::new();
        for p in &r {
            assert!(seen.insert(p.username.to_lowercase()), "{}", p.username);
            assert!(thea_store::username::check(p.username).is_ok(), "{}", p.username);
            assert!(p.location.chars().count() <= thea_server::session::PROFILE_LOCATION);
            assert!(p.about.chars().count() <= thea_server::session::PROFILE_ABOUT);
        }
        assert!(r.len() >= 30);
        assert_eq!(r.iter().filter(|p| p.role == Role::Admin).count(), 1);
        assert_eq!(r.iter().filter(|p| p.role == Role::Waiting).count(), 2);
    }
}
