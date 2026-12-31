//! Reading and writing .xlsx and .csv files.
mod read;
mod write;
mod page;
mod threads;
mod xls;
mod xls_out;
pub mod charts;
pub use read::{open_csv, open_xlsx, Opened};
use std::{cell::RefCell, sync::Arc};
type Card = Option<Arc<dyn engine::accel::Accel>>;
thread_local! { static CARD: RefCell<Card> = const { RefCell::new(None) }; }
/// Opens with the graphics card attached, so the first calculation of the file can use it.
pub fn with_card<T>(card: Card, f: impl FnOnce() -> T) -> T { let old = CARD.with(|c| c.replace(card)); let r = f(); CARD.with(|c| *c.borrow_mut() = old); r }
pub(crate) fn card() -> Card { CARD.with(|c| c.borrow().clone()) }
pub use xls::open_xls;
pub use xls_out::save_xls;
pub use write::{save_csv, save_with, save_xlsx, Pics};
use engine::book::Style;

/// Excel's numbered formats.
pub(crate) const BUILTIN: &[(u32, &str)] = &[(0, "General"), (1, "0"), (2, "0.00"), (3, "#,##0"), (4, "#,##0.00"), (9, "0%"), (10, "0.00%"), (11, "0.00E+00"), (12, "# ?/?"), (13, "# ??/??"), (14, "dd/mm/yyyy"), (15, "d-mmm-yy"), (16, "d-mmm"), (17, "mmm-yy"), (18, "h:mm AM/PM"), (19, "h:mm:ss AM/PM"), (20, "h:mm"), (21, "h:mm:ss"), (22, "dd/mm/yyyy h:mm"), (37, "#,##0;(#,##0)"), (38, "#,##0;[Red](#,##0)"), (39, "#,##0.00;(#,##0.00)"), (40, "#,##0.00;[Red](#,##0.00)"), (45, "mm:ss"), (46, "[h]:mm:ss"), (47, "mm:ss.0"), (48, "##0.0E+0"), (49, "@")];
pub(crate) const LINES: [&str; 7] = ["", "thin", "medium", "thick", "double", "dashed", "dotted"];
pub(crate) fn plain() -> Style { Style::default() }
