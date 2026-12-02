//! Runs a native Bevy app through `dx serve --hot-patch`, so edited systems are patched in while
//! the app keeps running.

use std::{io::ErrorKind, process::Command};

use anyhow::{Context as _, bail};
use cargo_metadata::{Metadata, Package};

use super::RunArgs;
use crate::external_cli::{CommandExt, arg_builder::ArgBuilder};

/// The Dioxus CLI, which drives the hotpatching build and serves the patches.
const DX: &str = "dx";
const HOTPATCHING_FEATURE: &str = "bevy/hotpatching";
/// Bevy loads assets relative to this, or to `CARGO_MANIFEST_DIR`, which `dx` does not set.
const ASSET_ROOT_VAR: &str = "BEVY_ASSET_ROOT";

pub(super) fn run(
    args: &RunArgs,
    package: Option<&Package>,
    metadata: &Metadata,
) -> anyhow::Result<()> {
    if args.is_web() {
        bail!("`--hotpatch` only supports native builds");
    }

    let Some(package) = package else {
        bail!("`--hotpatch` needs a package, select one with `--package`");
    };

    if !package.dependencies.iter().any(|dep| dep.name == "bevy") {
        bail!(
            "`--hotpatch` needs `bevy` as a direct dependency of `{}`",
            package.name
        );
    }

    match Command::new(DX).arg("--version").output() {
        Err(error) if error.kind() == ErrorKind::NotFound => bail!(
            "`--hotpatch` needs the Dioxus CLI (`{DX}`), install it with `cargo install dioxus-cli`"
        ),
        result => {
            result.with_context(|| format!("failed to run `{DX} --version`"))?;
        }
    }

    let asset_root = std::env::var_os(ASSET_ROOT_VAR).unwrap_or_else(|| {
        package
            .manifest_path
            .parent()
            .unwrap_or(&metadata.workspace_root)
            .as_os_str()
            .to_owned()
    });

    let cargo_args = &args.cargo_args;
    let features = cargo_args
        .feature_args
        .features
        .iter()
        .map(String::as_str)
        .chain([HOTPATCHING_FEATURE]);

    let mut dx_args = ArgBuilder::new()
        .arg("serve")
        .arg("--hot-patch")
        .add_with_value("--package", package.name.as_str())
        .add_opt_value("--bin", &cargo_args.target_args.bin)
        .add_opt_value("--example", &cargo_args.target_args.example)
        .add_flag_if("--release", cargo_args.compilation_args.is_release)
        .add_opt_value("--profile", &cargo_args.compilation_args.profile)
        .add_opt_value("--target", &cargo_args.compilation_args.target)
        .add_values_separately("--features", features)
        .add_flag_if("--all-features", cargo_args.feature_args.is_all_features)
        .add_flag_if(
            "--no-default-features",
            cargo_args.feature_args.is_no_default_features,
        );

    if !args.forward_args.is_empty() {
        dx_args = dx_args.add_with_value("--args", args.forward_args.join(" "));
    }

    CommandExt::new(DX)
        .args(dx_args)
        .env(ASSET_ROOT_VAR, Some(asset_root))
        .env("RUSTFLAGS", cargo_args.common_args.rustflags.clone())
        .ensure_status(args.auto_install())?;

    Ok(())
}
