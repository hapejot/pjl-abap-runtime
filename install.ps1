cargo install --path ./abap-compiler/
cargo build --release -p abap-rt
mv -force target/release/abap_rt.lib ~/.cargo/bin
