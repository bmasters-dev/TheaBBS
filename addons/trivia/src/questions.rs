//! The questions: written for TheaBBS. Each has four answers; the first
//! is the right one (they are shuffled when shown).

pub struct Question {
    pub text: &'static str,
    pub answers: [&'static str; 4],
}

const fn q(text: &'static str, answers: [&'static str; 4]) -> Question {
    Question { text, answers }
}

pub const ALL: &[Question] = &[
    q(
        "Which planet is closest to the Sun?",
        ["Mercury", "Venus", "Mars", "Earth"],
    ),
    q(
        "How many legs does a spider have?",
        ["Eight", "Six", "Ten", "Twelve"],
    ),
    q(
        "What is the largest ocean on Earth?",
        ["Pacific", "Atlantic", "Indian", "Arctic"],
    ),
    q(
        "Which gas do plants take in to make their food?",
        ["Carbon dioxide", "Oxygen", "Nitrogen", "Helium"],
    ),
    q(
        "How many sides does a hexagon have?",
        ["Six", "Five", "Seven", "Eight"],
    ),
    q(
        "What is water's boiling point at sea level, in degrees Fahrenheit?",
        ["212", "100", "180", "250"],
    ),
    q(
        "Which is the longest river in South America?",
        ["Amazon", "Paraná", "Orinoco", "Magdalena"],
    ),
    q(
        "How many minutes are in a day?",
        ["1,440", "1,200", "1,000", "2,400"],
    ),
    q(
        "What does a modem do?",
        [
            "Turns data into signals and back",
            "Stores files",
            "Prints pages",
            "Cools the computer",
        ],
    ),
    q(
        "In computing, how many bits are in a byte?",
        ["Eight", "Four", "Sixteen", "Two"],
    ),
    q("Which is the smallest prime number?", ["2", "1", "3", "0"]),
    q(
        "Which metal is liquid at room temperature?",
        ["Mercury", "Lead", "Tin", "Zinc"],
    ),
    q(
        "What is the hardest natural material?",
        ["Diamond", "Quartz", "Granite", "Steel"],
    ),
    q(
        "Which continent is the Sahara Desert on?",
        ["Africa", "Asia", "Australia", "South America"],
    ),
    q(
        "How many players does a soccer team have on the field?",
        ["Eleven", "Nine", "Ten", "Twelve"],
    ),
    q(
        "What color do you get by mixing blue and yellow paint?",
        ["Green", "Purple", "Orange", "Brown"],
    ),
    q(
        "Which organ pumps blood around the body?",
        ["The heart", "The liver", "The lungs", "The kidneys"],
    ),
    q(
        "What is the freezing point of water in degrees Celsius?",
        ["0", "32", "-10", "4"],
    ),
    q(
        "Which planet is known for its rings?",
        ["Saturn", "Mars", "Mercury", "Venus"],
    ),
    q(
        "How many continents are there?",
        ["Seven", "Five", "Six", "Eight"],
    ),
    q("What is 12 times 12?", ["144", "124", "132", "156"]),
    q(
        "Which instrument has 88 keys?",
        ["The piano", "The organ", "The accordion", "The harp"],
    ),
    q("What do bees make?", ["Honey", "Silk", "Milk", "Wax paper"]),
    q(
        "Which is the largest planet in our solar system?",
        ["Jupiter", "Saturn", "Neptune", "Earth"],
    ),
    q(
        "What is the capital of Japan?",
        ["Tokyo", "Kyoto", "Osaka", "Nagoya"],
    ),
    q(
        "How many hours does the Earth take to turn once?",
        ["About 24", "About 12", "About 48", "About 365"],
    ),
    q(
        "Which animal is the largest on Earth?",
        [
            "The blue whale",
            "The elephant",
            "The giraffe",
            "The great white shark",
        ],
    ),
    q("What is the chemical symbol for gold?", ["Au", "Ag", "Gd", "Go"]),
    q(
        "Which shape has three sides?",
        ["Triangle", "Square", "Pentagon", "Circle"],
    ),
    q(
        "What do you call a baby cat?",
        ["A kitten", "A cub", "A pup", "A foal"],
    ),
    q(
        "Which direction does the Sun rise in?",
        ["East", "West", "North", "South"],
    ),
    q("How many days are in a leap year?", ["366", "365", "364", "360"]),
    q(
        "What is the tallest mountain above sea level?",
        ["Everest", "K2", "Kilimanjaro", "Denali"],
    ),
    q(
        "In a bulletin board system, what is a sysop?",
        [
            "The one who runs it",
            "A kind of modem",
            "A file format",
            "A game",
        ],
    ),
    q(
        "Which of these is a programming language?",
        ["Rust", "Iron", "Copper", "Brass"],
    ),
    q("What is half of 250?", ["125", "150", "120", "115"]),
    q(
        "Which bird is a symbol of peace?",
        ["The dove", "The eagle", "The crow", "The owl"],
    ),
    q(
        "How many strings does a standard guitar have?",
        ["Six", "Four", "Five", "Seven"],
    ),
    q(
        "What is the main language of Brazil?",
        ["Portuguese", "Spanish", "French", "English"],
    ),
    q(
        "Which is not a primary color of light?",
        ["Yellow", "Red", "Green", "Blue"],
    ),
];
