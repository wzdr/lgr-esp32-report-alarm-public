use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    embuild::espidf::sysenv::output();

    println!("cargo:rerun-if-env-changed=QEMU_GPIO_SCRIPT_FILE");
    println!("cargo:rerun-if-env-changed=QEMU_GPIO_SCRIPT");

    // If a script file path is provided, also rerun build.rs when that file changes.
    if let Ok(path) = env::var("QEMU_GPIO_SCRIPT_FILE") {
        println!("cargo:rerun-if-changed={path}");
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is not set"));
    let generated = out_dir.join("qemu_gpio_script_embedded.rs");

    let script_text = match load_qemu_gpio_script() {
        Ok(script) => script,
        Err(err) => {
            println!(
                "cargo:warning=Failed to load QEMU GPIO script for embedding: {err}. Using empty script."
            );
            String::new()
        }
    };

    let delim = raw_string_delimiter(&script_text);
    let source = format!(
        "pub const QEMU_GPIO_SCRIPT_EMBEDDED: &str = r{delim}\"{script}\"{delim};\n",
        delim = delim,
        script = script_text
    );

    fs::write(&generated, source).expect("failed to write embedded QEMU GPIO script source");
}

fn load_qemu_gpio_script() -> Result<String, String> {
    if let Ok(path) = env::var("QEMU_GPIO_SCRIPT_FILE") {
        return fs::read_to_string(&path)
            .map_err(|err| format!("cannot read QEMU_GPIO_SCRIPT_FILE at '{path}': {err}"));
    }

    if let Ok(inline) = env::var("QEMU_GPIO_SCRIPT") {
        return Ok(inline);
    }

    Ok(String::new())
}

fn raw_string_delimiter(text: &str) -> String {
    let mut count = 0usize;
    loop {
        let hashes = "#".repeat(count);
        let closing = format!("\"{hashes}");
        if !text.contains(&closing) {
            return hashes;
        }
        count += 1;
    }
}
