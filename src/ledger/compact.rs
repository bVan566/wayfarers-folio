//! The Folio's desktop widget. The module fills it in; the host treats it like
//! any other widget.

use super::{COMPACT, connect};
use crate::ui;
use engine::theme_glue;
use engine::widgets::Widget;
use slint::{ComponentHandle, PlatformError};

struct Compact {
    view: ui::LedgerWidget,
}

pub fn create() -> Result<Box<dyn Widget>, PlatformError> {
    let view = ui::LedgerWidget::new()?;
    connect(&view.global::<ui::Ledger>());
    COMPACT.set(Some(view.as_weak()));
    Ok(Box::new(Compact { view }))
}

impl Widget for Compact {
    theme_glue!(view, ui::Theme);
}
