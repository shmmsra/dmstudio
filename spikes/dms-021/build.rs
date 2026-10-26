use std::process::Command;

const EXPECTED_SDCPP_COMMIT: &str = "e41fbcf455e0fbb45e08bd535b00d6cba865e921";

fn main() {
    println!("cargo:rerun-if-env-changed=SDCPP_SOURCE_DIR");
    let Some(source_dir) = std::env::var_os("SDCPP_SOURCE_DIR") else {
        println!("cargo:rustc-env=DMS021_SDCpp_COMMIT=not-built");
        return;
    };

    let output = Command::new("git")
        .args(["-C"])
        .arg(&source_dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .expect("run git to verify the stable-diffusion.cpp revision");
    assert!(
        output.status.success(),
        "SDCPP_SOURCE_DIR must be a git checkout of stable-diffusion.cpp"
    );
    let commit = String::from_utf8(output.stdout)
        .expect("git revision must be UTF-8")
        .trim()
        .to_owned();
    assert_eq!(
        commit, EXPECTED_SDCPP_COMMIT,
        "SDCPP_SOURCE_DIR must be pinned to {EXPECTED_SDCPP_COMMIT}"
    );
    println!("cargo:rustc-env=DMS021_SDCpp_COMMIT={commit}");
}
