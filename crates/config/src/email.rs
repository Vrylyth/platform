use email_address::Options;

use crate::{Error, constants::EMAIL_MAX_BYTES};

pub use email_address::EmailAddress;
pub use protos::core::email::v1::{send_request::Email, *};

pub fn parse_email(email: &str) -> Result<EmailAddress, Error> {
    let email = email.trim().to_lowercase();
    if email.len() > EMAIL_MAX_BYTES {
        return Err(Error::InvalidArgument(
            "the email address is too long".into(),
        ));
    }
    let options = Options::default().without_display_text();
    EmailAddress::parse_with_options(&email, options)
        .map_err(|_| Error::InvalidArgument("the email address is not valid".into()))
}
