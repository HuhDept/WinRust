//! topbar flyouts: macOS-style flyout painting (Control Center, Spotlight Start, menu rows).
//! (split out of fly.rs; shares its items through `super::*`).

use super::*;

mod folder;
mod launchpad;
mod menu;
mod mixer;
mod net;
mod quick;
mod start;

pub(in crate::fly::draw) use {mixer::mac_mixer, net::mac_net, quick::mac_quick};
pub(in crate::fly::draw) use menu::mac_menu_rows;
pub(in crate::fly::draw) use folder::paint as folders;
pub(in crate::fly) use menu::{mac_menu_drop, mac_menu_head, mac_menu_row};
pub(in crate::fly::draw) use start::mac_start;
