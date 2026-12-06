cargo install --features rfc --path ./abap-compiler/ --force
cargo build --release --features rfc -p abap-rt
mv -force target/release/abap_rt.lib ~/.cargo/bin
