use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy)]
pub(crate) struct TextStats {
    lines: usize,
    words: usize,
    characters: usize,
    tokens: usize,
}

impl TextStats {
    pub const FIELDS: [&str; 4] = ["Lines", "Words", "Characters", "Estimated tokens"];
    pub fn count(text: &str) -> Self {
        Self {
            lines: text.lines().count(),
            words: text.unicode_words().count(),
            characters: text.graphemes(true).count(),
            tokens: if text.is_empty() {
                0
            } else {
                tiktoken_rs::o200k_base_singleton().count_ordinary(text)
            },
        }
    }
    pub fn values(self) -> [String; 4] {
        [
            self.lines.to_string(),
            self.words.to_string(),
            self.characters.to_string(),
            format!("{} (o200k_base)", self.tokens),
        ]
    }
}
