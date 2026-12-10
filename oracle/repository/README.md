# oracle/repository

`build.sh /path/to/casparcg-client` compiles the original
`src/Repository` (RrupDevice, RepositoryDevice, RepositoryChangeModel) with
`rrup_oracle.cpp`, which plays a repository server from
`crates/caspar-repository/tests/data/rrup_script.txt` (chunks split inside
UTF-8 characters, several messages per read, unknown commands, a dropped
connection and the reconnect) and records every signal. Output:
`crates/caspar-repository/tests/data/rrup_golden.txt`. It takes about six
seconds because it waits out the original's reconnect timer.
