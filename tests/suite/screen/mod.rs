mod attributes;
mod cursor;
mod damage;
mod edit;
mod reset;
mod resize;
mod screens;
mod scroll;
mod text;
mod viewport;

use crate::support::Suite;

pub fn register(suite: &mut Suite) {
    suite.area("screen", |suite| {
        suite.area("text", text::register);
        suite.area("cursor", cursor::register);
        suite.area("edit", edit::register);
        suite.area("scroll", scroll::register);
        suite.area("resize", resize::register);
        suite.area("reset", reset::register);
        suite.area("attributes", attributes::register);
        suite.area("screens", screens::register);
        suite.area("damage", damage::register);
        suite.area("viewport", viewport::register);
    });
}
