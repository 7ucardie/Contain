//! `contain`: Contain's window on its own, or a module of Patina's window.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Patina starts Contain this way to draw it inside its own window. Nothing else on the command
    // line is read: no argument names a target or acts.
    #[cfg(target_os = "macos")]
    if std::env::args().nth(1).as_deref() == Some(contain::module::ARG) {
        return Ok(contain::serve_module()?);
    }
    contain::run()
}
