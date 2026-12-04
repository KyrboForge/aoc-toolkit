use crate::application::auth::{AuthStatus, LocalAuthStatus, SessionSource};

pub(crate) const MANUAL_LOGIN_HELP: &str = "\
Manual authentication:
  1. Open https://adventofcode.com and sign in to your account.
  2. Open your browser's developer tools.
  3. Locate cookies for adventofcode.com
     (Application in Chromium, Storage in Firefox).
  4. Copy the value of your own session cookie.
  5. Paste it into the secure terminal prompt.

Never share your session token or commit it to version control.
The token is stored in your system credential store.";

pub(crate) fn print_login_instructions() {
    println!("{MANUAL_LOGIN_HELP}");
    println!();
}

pub(crate) fn print_login_success() {
    println!("✓ Session stored securely.");
    println!();
    println!("New network requests may be temporarily deferred after authentication.");
    println!("Cached puzzle inputs remain available.");
}

pub(crate) fn print_auth_status(status: AuthStatus) {
    match status {
        AuthStatus::Authenticated(source) => {
            println!("✓ Authenticated with Advent of Code.");

            println!("  Source: {}", session_source_label(source));
        }

        AuthStatus::Expired(source) => {
            println!("✗ Session is no longer valid.");

            println!("  Source: {}", session_source_label(source));

            match source {
                SessionSource::Environment => {
                    println!("Update or unset SESSION_ID.");
                }

                SessionSource::Dotenv => {
                    println!("Update or remove SESSION_ID in .env.");
                }

                SessionSource::CredentialStore => {
                    println!("Run `aoc auth login`.");
                }
            }
        }

        AuthStatus::Missing => {
            println!("No session configured.");
            println!("Run `aoc auth login`.");
        }
    }
}

pub(crate) fn print_local_auth_status(status: LocalAuthStatus) {
    match status {
        LocalAuthStatus::Recognized(source) => {
            println!("✓ Session recognized from local cache.");
            println!("  Source: {}", session_source_label(source));
            println!("  Run `aoc auth status --verify` to verify online.");
        }

        LocalAuthStatus::Unverified(source) => {
            println!("! Session configured but not verified.");
            println!("  Source: {}", session_source_label(source));
            println!("  Run `aoc auth status --verify` to verify online.");
        }

        LocalAuthStatus::Missing => print_auth_status(AuthStatus::Missing),
    }
}

pub(crate) fn print_logout_success() {
    println!("✓ Stored session removed.");
    println!("SESSION_ID overrides are not affected.");
}

pub(super) fn session_source_label(source: SessionSource) -> &'static str {
    match source {
        SessionSource::Environment => "SESSION_ID",
        SessionSource::Dotenv => ".env",
        SessionSource::CredentialStore => "System credential store",
    }
}
