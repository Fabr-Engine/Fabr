# SDK build notes

Working branch: `sdk-1.0`. Objective: Fabr Rust SDK modelled on Unity, tracked in
`docs/API_COVERAGE.md`. Steps are committed individually; the 10k and 1M Fabr benchmarks are
re-run after every step (regression budget 5%).

## Baseline benchmarks (before this branch)

Real Wayland display, vsync off, MAILBOX, 200 frames (1M) / 300 frames (10k), in
`/tmp/opencode/bench/fabr/build{,10k,1m}` (outside the repo, not modified by this branch):

- 10k cubes: 0.819 ms avg (1222 fps)
- 1M cubes: 15.29 ms avg (65.4 fps)

## Known blockers / open items

- DX12/Metal backends and Windows/macOS export verification need toolchains not installed here.
- C# host tests require `dotnet` (present on this machine); they degrade to a clear error when
  the SDK is absent.
