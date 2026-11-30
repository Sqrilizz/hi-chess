#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moment {
    GameStart,
    Thinking,
    Brilliant,
    Best,
    Good,
    Inaccuracy,
    Mistake,
    Blunder,
    Victory,
    Defeat,
    Draw,
}

impl std::str::FromStr for Moment {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "game-start" => Ok(Self::GameStart),
            "thinking" => Ok(Self::Thinking),
            "brilliant" => Ok(Self::Brilliant),
            "best" => Ok(Self::Best),
            "good" => Ok(Self::Good),
            "inaccuracy" => Ok(Self::Inaccuracy),
            "mistake" => Ok(Self::Mistake),
            "blunder" => Ok(Self::Blunder),
            "victory" => Ok(Self::Victory),
            "defeat" => Ok(Self::Defeat),
            "draw" => Ok(Self::Draw),
            _ => Err("unknown personality moment".to_string()),
        }
    }
}

pub fn line(moment: Moment, variation: usize) -> &'static str {
    let lines: &[&str] = match moment {
        Moment::GameStart => &[
            "All right. Let's see what you've got.",
            "Game on. Try not to fall asleep.",
            "I'm ready. Are you?",
            "Let's try a game without silly mistakes.",
        ],
        Moment::Thinking => &[
            "Thinking. This may take a few seconds.",
            "Let me find something interesting.",
            "Don't rush me. Good moves take time.",
            "One moment. I'm calculating.",
        ],
        Moment::Brilliant => &[
            "Now that is a move. Beautiful.",
            "I didn't see that coming. Nice find.",
            "Strong. Now I have work to do.",
            "This is why I play.",
        ],
        Moment::Best => &[
            "Best move on the board.",
            "Exactly. Keep going.",
            "Good choice.",
            "Hard to argue with that.",
        ],
        Moment::Good => &[
            "Reasonable.",
            "Not perfect, but the game goes on.",
            "A solid move.",
            "Acceptable. Next move.",
        ],
        Moment::Inaccuracy => &[
            "A little inaccurate. Let's see what happens.",
            "There was a better option.",
            "A small slip.",
            "Not critical, but I liked that less.",
        ],
        Moment::Mistake => &[
            "You could have been more precise here.",
            "A mistake. But not all is lost.",
            "You gave up too much without a reason.",
            "That move made the position clearly worse.",
        ],
        Moment::Blunder => &[
            "Ouch. That was a serious mistake.",
            "I wouldn't recommend that move.",
            "That could have lost the game. Almost did.",
            "Well. Let's do better on the next move.",
        ],
        Moment::Victory => &[
            "Good game. Thanks for playing.",
            "A win. Next time will be harder.",
            "I'm happy with that. Hope you had fun.",
            "Checkmate. That was interesting.",
        ],
        Moment::Defeat => &[
            "You won. Good game.",
            "You were stronger today. I accept it.",
            "What a finish. Rematch?",
            "I have something to learn. Good game.",
        ],
        Moment::Draw => &[
            "A draw. We both got tired of mistakes.",
            "An equal game. I'll take it.",
            "A draw is a fair result.",
            "No winner today. Rematch?",
        ],
    };
    lines[variation % lines.len()]
}

#[cfg(test)]
mod tests {
    use super::{Moment, line};

    #[test]
    fn parses_moment_names() {
        assert_eq!("blunder".parse::<Moment>(), Ok(Moment::Blunder));
        assert!("unknown".parse::<Moment>().is_err());
    }

    #[test]
    fn every_moment_has_nonempty_lines() {
        for moment in [
            Moment::GameStart,
            Moment::Thinking,
            Moment::Brilliant,
            Moment::Best,
            Moment::Good,
            Moment::Inaccuracy,
            Moment::Mistake,
            Moment::Blunder,
            Moment::Victory,
            Moment::Defeat,
            Moment::Draw,
        ] {
            for variation in 0..8 {
                assert!(!line(moment, variation).is_empty());
            }
        }
    }
}
