//! O lema e as características do Ced: as mesmas palavras na tela inicial, no README e na capa do repositório (o site, em outro repositório, repete-as).
pub const MOTTO: &str = "The code editor you make your own";
pub const TAGS: [&str; 3] = ["Customizable", "TypeScript extensions", "AI controllable"];

#[cfg(test)]
mod tests {
    #[test]
    fn the_readme_says_the_same() {
        let text = include_str!("../README.md");
        for t in super::TAGS.iter().chain([&super::MOTTO]) { assert!(text.contains(t), "{t}"); }
    }
}
