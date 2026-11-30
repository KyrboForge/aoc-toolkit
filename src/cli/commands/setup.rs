use clap::Args;

use crate::application::auth::{self, AuthStatus, SessionSource};
use crate::cli::error::CliError;
use crate::cli::output::auth::MANUAL_LOGIN_HELP;
use crate::cli::output::setup::{print_session_verified, print_setup_complete, print_welcome};

#[derive(Debug, Args)]
#[command(after_help = MANUAL_LOGIN_HELP)]
pub struct SetupArgs {
    /// Authenticate manually without opening the browser
    #[arg(long)]
    manual: bool,
}

pub(crate) fn execute(args: &SetupArgs) -> Result<(), CliError> {
    print_welcome();

    match auth::status()? {
        AuthStatus::Authenticated(source) => {
            print_session_verified(source);
        }

        AuthStatus::Missing | AuthStatus::Expired(SessionSource::CredentialStore) => {
            super::auth::login(args.manual)?;
        }

        AuthStatus::Expired(SessionSource::Environment | SessionSource::Dotenv) => {
            return Err(CliError::SessionOverrideRejected);
        }
    }

    print_setup_complete();

    Ok(())
}
