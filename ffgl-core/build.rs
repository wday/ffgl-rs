use bindgen::Bindings;
use std::env;
use std::path::{Path, PathBuf};

fn fail(msg: &str) -> ! {
    eprintln!("ffgl-core build error: {msg}");
    std::process::exit(1);
}

/// Use xcrun to find the path to the macOS SDK.
#[cfg(target_os = "macos")]
fn macos_get_framework_sdk_path() -> String {
    let output = match std::process::Command::new("xcrun")
        .args(["--show-sdk-path"])
        .output()
    {
        Ok(out) => out,
        Err(err) => fail(&format!("failed to execute xcrun: {err}")),
    };

    let path = match String::from_utf8(output.stdout) {
        Ok(s) => s,
        Err(err) => fail(&format!("failed to parse xcrun output: {err}")),
    };
    format!("{}/System/Library/Frameworks", path.trim())
}

fn ensure_submodules_initialized() {
    let ffglsdk_header = Path::new("FFGLSDK/Include/FFGL.h");
    let resolume_header = Path::new("ffgl-resolume/source/lib/ffgl/FFGL.h");

    if !ffglsdk_header.exists() || !resolume_header.exists() {
        println!("cargo:warning=Git submodules not initialized, attempting to initialize...");

        let output = std::process::Command::new("git")
            .args(["submodule", "update", "--init", "--recursive"])
            .output();

        match output {
            Ok(result) => {
                if !result.status.success() {
                    let stderr = String::from_utf8_lossy(&result.stderr);
                    println!("cargo:warning=Failed to initialize submodules: {stderr}");
                    println!(
                        "cargo:warning=Please run 'git submodule update --init --recursive' manually"
                    );
                }
            }
            Err(e) => {
                println!("cargo:warning=Failed to run git command: {e}");
                println!(
                    "cargo:warning=Please run 'git submodule update --init --recursive' manually"
                );
            }
        }
    }
}

fn generate_bindings(clang_args: &[&str]) -> Bindings {
    match bindgen::Builder::default()
        .clang_args(clang_args)
        .header("wrapper.h")
        .layout_tests(false)
        .generate()
    {
        Ok(b) => b,
        Err(err) => fail(&format!("bindgen failed to generate FFGL bindings: {err}")),
    }
}

fn build_to_out_file(bindings: Bindings, file: &Path) {
    if let Err(err) = bindings.write_to_file(file) {
        fail(&format!(
            "could not write bindings to {}: {err}",
            file.display()
        ));
    }
}

fn main() {
    println!("cargo:rerun-if-env-changed=BINDGEN_EXTRA_CLANG_ARGS");
    ensure_submodules_initialized();

    #[cfg(target_os = "macos")]
    let (clang_args_ffgl, clang_args_ffgl2) = {
        let macos_framework_path = macos_get_framework_sdk_path();
        let ffgl = vec![
            "-x".to_string(),
            "c++".to_string(),
            "-IFFGLSDK/Include".to_string(),
            "-F".to_string(),
            macos_framework_path.clone(),
            "-framework".to_string(),
            "OpenGL".to_string(),
        ];
        let ffgl2 = vec![
            "-x".to_string(),
            "c++".to_string(),
            "-Iffgl-resolume/source/lib/ffgl".to_string(),
            "-F".to_string(),
            macos_framework_path,
            "-framework".to_string(),
            "OpenGL".to_string(),
        ];
        (ffgl, ffgl2)
    };

    #[cfg(target_os = "windows")]
    let (clang_args_ffgl, clang_args_ffgl2) = {
        println!("cargo:rustc-link-lib=opengl32");
        let ffgl = vec![
            "-x".to_string(),
            "c++".to_string(),
            "-IFFGLSDK/Include".to_string(),
        ];
        let ffgl2 = vec![
            "-x".to_string(),
            "c++".to_string(),
            "-Iffgl-resolume/source/lib/ffgl".to_string(),
            "-Iffgl-resolume/deps/glew-2.1.0/include".to_string(),
        ];
        (ffgl, ffgl2)
    };

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let (clang_args_ffgl, clang_args_ffgl2) = {
        let ffgl = vec![
            "-x".to_string(),
            "c++".to_string(),
            "-IFFGLSDK/Include".to_string(),
        ];
        let ffgl2 = vec![
            "-x".to_string(),
            "c++".to_string(),
            "-Iffgl-resolume/source/lib/ffgl".to_string(),
        ];
        (ffgl, ffgl2)
    };

    let out_dir_str = match env::var("OUT_DIR") {
        Ok(val) => val,
        Err(err) => fail(&format!("env variable OUT_DIR not found: {err}")),
    };
    let out_dir = PathBuf::from(out_dir_str);

    let args1: Vec<&str> = clang_args_ffgl.iter().map(String::as_str).collect();
    let args2: Vec<&str> = clang_args_ffgl2.iter().map(String::as_str).collect();

    build_to_out_file(generate_bindings(&args1), &out_dir.join("ffgl1.rs"));
    build_to_out_file(generate_bindings(&args2), &out_dir.join("ffgl2.rs"));
}
