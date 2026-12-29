//! Every component of the app in each of its states, in any of its themes:
//!
//! ```text
//! cargo run --example gallery --features testkit
//! ```

fn main() {
    if let Err(why) = terminal_studio_app::testkit::gallery() {
        eprintln!("the gallery could not be opened: {why}");
        std::process::exit(1);
    }
}
