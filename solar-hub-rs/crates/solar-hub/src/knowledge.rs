//! Sourced facts about improving a solar system, split into short topics.
//!
//! The text lives in `skills/pv-optimization-sources.md`. A question gets only
//! the topics that match it, because small local models have little room.

use crate::agent::normalize;
use serde::Serialize;

const TEXT: &str = include_str!("../skills/pv-optimization-sources.md");

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Topic {
    pub id: &'static str,
    pub title: &'static str,
    /// Word beginnings without accents that lead to this topic; `=` at the
    /// end asks for the whole word.
    pub keywords: Vec<&'static str>,
    pub text: &'static str,
}

/// Sections written as `## id: Title` with a `Keywords:` line below.
pub fn topics() -> Vec<Topic> {
    TEXT.split("\n## ")
        .skip(1)
        .filter_map(|section| {
            let (heading, rest) = section.split_once('\n')?;
            let (id, title) = heading.trim().split_once(": ")?;
            let (words, text) = rest
                .trim_start()
                .strip_prefix("Keywords: ")?
                .split_once('\n')?;
            Some(Topic {
                id,
                title,
                keywords: words.split(',').map(str::trim).collect(),
                text: text.trim(),
            })
        })
        .collect()
}

/// Topics for a question, the best match first.
pub fn find(question: &str, limit: usize) -> Vec<Topic> {
    let question = normalize(question);
    let words: Vec<&str> = question
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mut found: Vec<(usize, Topic)> = topics()
        .into_iter()
        .filter_map(|topic| {
            let hits = topic
                .keywords
                .iter()
                .filter(|k| match k.strip_suffix('=') {
                    Some(whole) => words.contains(&whole),
                    None => words.iter().any(|w| w.starts_with(*k)),
                })
                .count();
            let hits = if topic.id == question.trim() {
                100
            } else {
                hits
            };
            (hits > 0).then_some((hits, topic))
        })
        .collect();
    found.sort_by_key(|(hits, _)| std::cmp::Reverse(*hits));
    found.into_iter().take(limit).map(|(_, t)| t).collect()
}

/// The matching topics as text for a language model.
pub fn context(question: &str) -> String {
    let found = find(question, 3);
    if found.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\nSourced knowledge for this question (say which source a number comes from; do not add numbers that are not here or in the telemetry):\n",
    );
    for topic in found {
        out.push_str(&format!("### {}\n{}\n", topic.title, topic.text));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_topic_is_complete_and_sourced() {
        let topics = topics();
        assert_eq!(topics.len(), TEXT.matches("\n## ").count());
        assert!(topics.len() >= 10);
        for topic in &topics {
            assert!(
                topic.text.contains("](https://"),
                "{} has no source",
                topic.id
            );
            assert!(
                topic.text.chars().count() < 2600,
                "{} is too long",
                topic.id
            );
            for word in &topic.keywords {
                assert_eq!(*word, normalize(word), "{}", topic.id);
                assert!(!word.contains(' ') && !word.is_empty(), "{}", topic.id);
            }
        }
        let mut ids: Vec<_> = topics.iter().map(|t| t.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), topics.len());
    }

    #[test]
    fn questions_find_their_topic() {
        for (question, id) in [
            ("Oplatia sa mi optimizéry na panely?", "optimizers"),
            ("Mám umyť panely?", "soiling"),
            ("Aký sklon a orientácia sú najlepšie?", "orientation"),
            ("When should the battery charge?", "battery"),
            ("Ako nastaviť bojler na prebytok?", "hot-water"),
            ("Prečo Deye nedodáva do siete?", "deye-modes"),
            ("Kedy nabíjať auto?", "ev-charging"),
            (
                "How do I use surplus every evening for the EV?",
                "ev-charging",
            ),
            ("Koľko má vyrobiť podľa PVGIS?", "expected-production"),
        ] {
            assert_eq!(
                find(question, 3).first().map(|t| t.id),
                Some(id),
                "{question}"
            );
        }
        assert!(find("ahoj", 3).is_empty());
        assert_eq!(find("soiling", 1)[0].id, "soiling");
    }
}
