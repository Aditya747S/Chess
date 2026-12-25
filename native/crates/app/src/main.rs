//! Native Chess entry point, built only with `--features gpui-app`.

#[cfg(feature = "gpui-app")]
fn main() {
    app::gpui_app::run();
}

#[cfg(not(feature = "gpui-app"))]
fn main() {}
