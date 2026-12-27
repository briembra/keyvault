/// Messages are written for end users: say what to do next, never include secrets.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("That password or recovery code is not right. Please try again.")]
    WrongSecret,
    #[error("Please choose a password of at least {0} characters.")]
    PasswordTooShort(usize),
    #[error("A vault already exists here. Open it instead of making a new one.")]
    AlreadyExists,
    #[error("No vault was found here.")]
    NotFound,
    #[error("That item no longer exists.")]
    NoSuchItem,
    #[error("The vault file is damaged or was changed. Restore a backup.")]
    Damaged,
    #[error("This vault was made by a newer version. Please update the app.")]
    NewerVersion,
    #[error("Your computer could not provide random numbers. Restart and try again.")]
    Random,
    #[error("The vault file could not be read or written: {0}")]
    Storage(#[from] rusqlite::Error),
    #[error("The vault file could not be created: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
