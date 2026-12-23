// SPDX-License-Identifier: AGPL-3.0-only
/// The interface is optional to compile: its folder only has to exist.
fn main() -> std::io::Result<()> {
    std::fs::create_dir_all("../../web/build")?;
    println!("cargo::rerun-if-changed=../../web/build");
    Ok(())
}
