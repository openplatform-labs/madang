//! A store: a repository with a list of modules and their files. `docs/PACKAGES.md`, section 7.
//!
//! The program never goes there itself. The browser of the administrator brings the list and the files, and what they say is
//! believed only as far as it can be checked here.

pub mod choose;
pub mod list;
pub mod make;

/// The list in the repository.
pub const LIST: &str = "store.json";
/// The folder of the files in it.
pub const FILES: &str = "modules";
/// Where the files of a public repository are. Others may read them from a page, unlike those of a release.
pub const ADDRESS: &str = "https://raw.githubusercontent.com";
/// The newest that has been put there, whatever the branch is called.
pub const NEWEST: &str = "HEAD";

/// The owner and the name of a repository, as in the address of its page.
pub fn is_repository(text: &str) -> bool {
    match text.split_once('/') {
        Some((owner, name)) => is_step(owner) && is_step(name),
        None => false,
    }
}

/// What can stand between two slashes of an address without a meaning of its own.
fn is_step(text: &str) -> bool {
    let fits = |letter: char| letter.is_ascii_alphanumeric() || "._-".contains(letter);
    !text.is_empty() && text.len() <= 100 && !text.starts_with('.') && text.chars().all(fits)
}

/// Where the browser finds a file. Every part has been checked, so nothing in a list can lead anywhere else.
pub fn address(repository: &str, at: &str, path: &str) -> String {
    format!("{ADDRESS}/{repository}/{at}/{path}")
}
