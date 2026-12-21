//! Builds the vendored libgsm with its default configuration
//! (`-DSASR -DWAV49`, see libgsm's Makefile and AOSP's Android.bp).

fn main() {
    let files = [
        "add.c",
        "code.c",
        "decode.c",
        "gsm_create.c",
        "gsm_decode.c",
        "gsm_destroy.c",
        "gsm_encode.c",
        "gsm_explode.c",
        "gsm_implode.c",
        "gsm_option.c",
        "long_term.c",
        "lpc.c",
        "preprocess.c",
        "rpe.c",
        "short_term.c",
        "table.c",
    ];
    let mut build = cc::Build::new();
    build
        .include("libgsm/inc")
        .define("SASR", None)
        .define("WAV49", None)
        .define("NeedFunctionPrototypes", "1")
        .define("NDEBUG", None)
        .warnings(false);
    // libgsm's Makefile uses -O2; GSM_REF_OPT=3 rebuilds at -O3 for a
    // like-for-like benchmark against the Rust release profile.
    let opt: u32 = std::env::var("GSM_REF_OPT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2);
    build.opt_level(opt);
    println!("cargo:rerun-if-env-changed=GSM_REF_OPT");
    for f in files {
        build.file(format!("libgsm/src/{f}"));
        println!("cargo:rerun-if-changed=libgsm/src/{f}");
    }
    println!("cargo:rerun-if-changed=libgsm/inc");
    build.compile("gsm");
}
