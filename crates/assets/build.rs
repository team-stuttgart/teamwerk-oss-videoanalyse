fn main() {
    println!("cargo:rerun-if-env-changed=HB_PAYLOAD");
    if std::env::var_os("CARGO_FEATURE_PAYLOAD").is_some() {
        match std::env::var("HB_PAYLOAD") {
            Ok(p) if !p.is_empty() => println!("cargo:rerun-if-changed={p}"),
            _ => panic!("feature `payload` needs HB_PAYLOAD=<path of the tar.gz payload>"),
        }
    }
}
