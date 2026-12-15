Linking WPCAP.lib
=================

Download the NpCap SDK and store somewhere.

Add the file `.cargo/config.toml` to the package using `pcap`:

```toml
[build]
rustflags = ["-L", "path/to/wpcap"]
```