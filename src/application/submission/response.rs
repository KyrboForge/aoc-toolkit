use scraper::{Html, Selector};

use super::{
    MIN_COOLDOWN_SECONDS, SubmissionOutcome, TransportResponse, UNCERTAIN_COOLDOWN_SECONDS,
};

const UNRECOGNIZED_WAIT_SECONDS: u64 = 3600;

/// Classifies an HTTP response and returns the effective cooldown in seconds.
#[must_use]
pub fn parse_response(response: &TransportResponse) -> (SubmissionOutcome, u64) {
    use SubmissionOutcome::{AuthenticationRequired, Cooldown, Locked, Unknown};

    let document = Html::parse_document(&response.body);
    let text = document
        .root_element()
        .descendants()
        .filter_map(|node| {
            let text = node.value().as_text()?;
            // AoC echoes a submitted guess in a <code> element.
            (!node.ancestors().any(|parent| {
                parent
                    .value()
                    .as_element()
                    .is_some_and(|element| element.name() == "code")
            }))
            .then_some(text.text.as_ref())
        })
        .collect::<String>();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let server_wait = server_wait(&text);
    let outcome = match response.status {
        200 => classify_article(&document),
        // A redirect does not prove the guess went unevaluated, so it stays `Unknown`.
        401 | 403 => AuthenticationRequired,
        400 if response.body.to_ascii_lowercase().contains("please log in") => {
            AuthenticationRequired
        }
        404 if response
            .body
            .to_ascii_lowercase()
            .contains("before it unlocks") =>
        {
            Locked
        }
        429 => Cooldown,
        _ => Unknown,
    };
    let retry_after = response.retry_after_seconds.unwrap_or_default();
    let fallback = match (outcome, server_wait) {
        (Unknown, _) => UNCERTAIN_COOLDOWN_SECONDS,
        (Cooldown, None) if response.status == 200 || response.retry_after_seconds.is_none() => {
            UNCERTAIN_COOLDOWN_SECONDS
        }
        _ => MIN_COOLDOWN_SECONDS,
    };
    let cooldown = fallback
        .max(server_wait.unwrap_or_default())
        .max(retry_after);
    (outcome, cooldown)
}

fn classify_article(document: &Html) -> SubmissionOutcome {
    use SubmissionOutcome::{
        AlreadySolved, Cooldown, Correct, Incorrect, TooHigh, TooLow, Unknown,
    };

    let selector = Selector::parse("main > article").expect("valid article selector");
    let mut articles = document.select(&selector);
    let Some(article) = articles.next() else {
        return Unknown;
    };
    if articles.next().is_some() {
        return Unknown;
    }
    let text = article.text().collect::<String>();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.starts_with("That's the right answer") {
        Correct
    } else if let Some(rest) = text.strip_prefix("That's not the right answer") {
        let detail = rest.trim_start_matches([';', '.', ',', ' ']);
        if detail.starts_with("your answer is too high") {
            TooHigh
        } else if detail.starts_with("your answer is too low") {
            TooLow
        } else {
            Incorrect
        }
    } else if text.starts_with("You gave an answer too recently") {
        Cooldown
    } else if text.starts_with("You don't seem to be solving the right level") {
        AlreadySolved
    } else {
        Unknown
    }
}

fn server_wait(text: &str) -> Option<u64> {
    let text = text.to_ascii_lowercase();
    let mut longest = None;
    let mut saw_preamble = false;
    let in_word = |c: char| c.is_alphanumeric() || c == '_';
    for (index, _) in text.match_indices("wait") {
        let before = &text[..index];
        let after = &text[index + "wait".len()..];
        if before.ends_with(in_word) || after.starts_with(in_word) {
            continue;
        }
        // The standard rate-limit preamble refers to the duration given later.
        if before.ends_with("you have to ")
            && after.starts_with(" after submitting an answer before trying again")
        {
            saw_preamble = true;
            continue;
        }
        let seconds = if let Some((_, duration)) = before
            .strip_suffix(" left to ")
            .and_then(|prefix| prefix.rsplit_once("you have "))
        {
            rate_limit_duration(duration)
        } else {
            let instruction = after.split(['.', '!', '?', ';']).next().unwrap_or_default();
            if !before.ends_with("please ") && !instruction.contains(" before trying again") {
                continue;
            }
            wrong_answer_duration(instruction)
        }
        .unwrap_or(UNRECOGNIZED_WAIT_SECONDS);
        longest = longest.max(Some(seconds));
    }
    longest.or(saw_preamble.then_some(UNRECOGNIZED_WAIT_SECONDS))
}

fn wrong_answer_duration(after: &str) -> Option<u64> {
    let (duration, _) = after
        .strip_prefix(' ')?
        .split_once(" before trying again")?;
    let minutes: u64 = if duration == "one minute" {
        1
    } else {
        duration
            .strip_suffix(" minutes")
            .or_else(|| duration.strip_suffix(" minute"))?
            .parse()
            .ok()?
    };
    Some(minutes.saturating_mul(60))
}

fn rate_limit_duration(duration: &str) -> Option<u64> {
    if let Some((minutes, seconds)) = duration.split_once("m ") {
        return Some(
            minutes
                .parse::<u64>()
                .ok()?
                .saturating_mul(60)
                .saturating_add(seconds.strip_suffix('s')?.parse().ok()?),
        );
    }
    if let Some(minutes) = duration.strip_suffix('m') {
        return Some(minutes.parse::<u64>().ok()?.saturating_mul(60));
    }
    duration.strip_suffix('s')?.parse().ok()
}
