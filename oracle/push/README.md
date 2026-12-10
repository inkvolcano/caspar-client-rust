# push_oracle

Compiles the original `src/Push/PushWindow.cpp` and `AssignmentsDialog.cpp`
against Qt 6 (Widgets, offscreen) and prints what they produce for every case in
`crates/caspar-push/tests/golden/push.cases`.

```
sudo apt install qt6-base-dev
oracle/push/build.sh /path/to/casparcg-client
```

Regenerates `crates/caspar-push/tests/golden/push.golden` and records the
original's commit in `ORIGINAL_COMMIT`. The only liberty taken is
`#define private public` to reach `humanBytes` and `isProtected`.
