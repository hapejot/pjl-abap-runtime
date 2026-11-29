cargo install --path ./abap-compiler/
cargo build --release -p abap-rt
mv -f target/release/libabap_rt.a ~/.cargo/bin
