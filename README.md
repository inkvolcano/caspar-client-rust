# caspar-client-rust

A full Rust rewrite of the customised CasparCG Client
([inkvolcano/casparcg-client](https://github.com/inkvolcano/casparcg-client)).

It is a port, not a wrapper: no part of the Qt/C++ client is linked in. The
behaviour that operators and servers depend on (the exact AMCP text, the
database schema, the rundown file format, the autoplay rules) is reproduced
and checked against the original, which is compiled as a test oracle.

See [PORTING.md](PORTING.md) for the module map, the order of work and the
rules the port follows.

## Building

```
cargo build
cargo test
```

The oracle tests additionally need Qt 6 development headers
(`apt install qt6-base-dev`) and a checkout of the original client; see
[oracle/README.md](oracle/README.md).

## Licence

GPL-3.0, as the client it is ported from.
