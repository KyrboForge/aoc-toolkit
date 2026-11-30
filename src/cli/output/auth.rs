use crate::application::auth::AuthStatus;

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
}

pub(crate) fn print_auth_status(status: AuthStatus) {
    match status {
        AuthStatus::Authenticated => {
            println!("✓ Authenticated with Advent of Code.");
        }

        AuthStatus::Expired => {
            println!("✗ Stored session is no longer valid.");
            println!("Run `aoc auth login`.");
        }

        AuthStatus::Missing => {
            println!("No stored session.");
            println!("Run `aoc auth login`.");
        }
    }

    println!("SESSION_ID overrides the stored session.");
}

pub(crate) fn print_logout_success() {
    println!("✓ Stored session removed.");
    println!("SESSION_ID overrides are not affected.");
}
