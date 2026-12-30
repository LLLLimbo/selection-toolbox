fn main() {
    // sqlx::migrate! tracks changes to existing SQL files, but adding a new
    // migration must also invalidate previously built binaries.
    println!("cargo:rerun-if-changed=migrations");
}
