//! Config and shell integration: `init`, `apply`, `uninstall`, `setup` (wizard) and `theme`.

pub mod alias;
pub mod apply;
pub mod channels;
pub mod env_loader;
pub mod init;
pub mod snip;
pub mod tasks;
pub mod theme;
#[cfg(feature = "tui")]
pub mod tui;
pub mod uninstall;
pub mod wizard;
