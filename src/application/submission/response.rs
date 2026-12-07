use scraper::{Html, Selector};

use super::{
    MIN_COOLDOWN_SECONDS, SubmissionOutcome, TransportResponse, UNCERTAIN_COOLDOWN_SECONDS,
};

/// Classifies an HTTP response and returns the effective cooldown in seconds.
#[must_use]
pub fn parse_response(response: &TransportResponse) -> (SubmissionOutcome, u64) {
    use SubmissionOutcome::{AuthenticationRequired, Cooldown, Locked, Unknown};

    let (outcome, server_wait) = match response.status {
        200 => classify_article(&response.body),
        300..=399 | 401 | 403 => (AuthenticationRequired, None),
        400 if response.body.to_ascii_lowercase().contains("please log in") => {
            (AuthenticationRequired, None)
        }
        404 if response
            .body
            .to_ascii_lowercase()
            .contains("before it unlocks") =>
        {
            (Locked, None)
        }
        429 => (Cooldown, None),
        _ => (Unknown, None),
    };
    let retry_after = response.retry_after_seconds.unwrap_or_default();
    let cooldown = match (outcome, server_wait) {
        (Unknown, _) => UNCERTAIN_COOLDOWN_SECONDS.max(retry_after),
        (Cooldown, None) if response.status == 200 || response.retry_after_seconds.is_none() => {
            UNCERTAIN_COOLDOWN_SECONDS.max(retry_after)
        }
        (_, wait) => MIN_COOLDOWN_SECONDS
            .max(wait.unwrap_or_default())
            .max(retry_after),
    };
    (outcome, cooldown)
}

fn classify_article(body: &str) -> (SubmissionOutcome, Option<u64>) {
    use SubmissionOutcome::{
        AlreadySolved, Cooldown, Correct, Incorrect, TooHigh, TooLow, Unknown,
    };

    let document = Html::parse_document(body);
    let selector = Selector::parse("main > article").expect("valid article selector");
    let mut articles = document.select(&selector);
    let Some(article) = articles.next() else {
        return (Unknown, None);
    };
    if articles.next().is_some() {
        return (Unknown, None);
    }
    let text = article.text().collect::<String>();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.starts_with("That's the right answer") {
        (Correct, None)
    } else if let Some(rest) = text.strip_prefix("That's not the right answer") {
        let detail = rest.trim_start_matches([';', '.', ',', ' ']);
        let outcome = if detail.starts_with("your answer is too high") {
            TooHigh
        } else if detail.starts_with("your answer is too low") {
            TooLow
        } else {
            Incorrect
        };
        (outcome, wrong_answer_wait(rest))
    } else if let Some(rest) = text.strip_prefix("You gave an answer too recently") {
        (Cooldown, rate_limit_wait(rest))
    } else if text.starts_with("You don't seem to be solving the right level") {
        (AlreadySolved, None)
    } else {
        (Unknown, None)
    }
}

fn wrong_answer_wait(text: &str) -> Option<u64> {
    text.to_ascii_lowercase()
        .split("wait ")
        .skip(1)
        .filter_map(|rest| {
            let (duration, _) = rest.split_once(" before trying again")?;
            let minutes: u64 = if duration == "one minute" {
                1
            } else {
                duration
                    .trim_end_matches('s')
                    .strip_suffix(" minute")?
                    .parse()
                    .ok()?
            };
            Some(minutes.saturating_mul(60))
        })
        .max()
}

fn rate_limit_wait(text: &str) -> Option<u64> {
    let (_, rest) = text.split_once("You have ")?;
    let (duration, _) = rest.split_once(" left to wait")?;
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
