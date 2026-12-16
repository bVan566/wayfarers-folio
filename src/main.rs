//! The Wayfarer's Folio: an RPG companion for World of Warcraft Forever
//! players. Every adventure has a story.
#![windows_subsystem = "windows"]

mod emblem;
mod ledger;

use engine::app::App;
use engine::widgets::Spec;

/// Slint code generated from `ui/`.
#[allow(clippy::all)]
pub mod ui {
    slint::include_modules!();
}

static FOLIO: App = App {
    name: "The Wayfarer's Folio",
    folder: "Wayfarers Folio",
    widgets: &[Spec {
        id: "folio",
        default_size: (264.0, 168.0),
        min_size: (176.0, 56.0),
        create: ledger::compact::create,
    }],
    template: include_str!("../assets/config.toml"),
    log_file: "wayfarers-folio.log",
    lock: "Local\\WayfarersFolio",
    host_class: "WayfarersFolioHost",
    emblem: Some(emblem::emblem),
    module: Some(&ledger::Folio),
};

fn main() {
    engine::launch(&FOLIO);
}

#[cfg(test)]
mod tests {
    #[test]
    fn template_matches_defaults() {
        let problems = engine::config::template_problems(super::FOLIO.template);
        assert!(problems.is_empty(), "{problems:?}");
    }
}
