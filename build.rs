//! Compiles the Slint UI (`ui/app.slint`) with the Fluent style (Windows 11 look; follows the
//! system's dark or light mode).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", config)?;
    Ok(())
}
