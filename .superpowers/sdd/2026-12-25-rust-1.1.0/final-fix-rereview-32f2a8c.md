# Independent scoped re-review: 32f2a8c

Range: `b4f2a13..32f2a8c`. Reviewer session:
`ses_d4ebd044cffeIHhNoE7QpxSrXW`. Read-only review; no product changes,
application launches, installer execution or production writes.

**All six reopened implementation items PASS. Release remains BLOCKED /
NOT ACCEPTED.** No confirmed severe, high or medium functional finding.

## Evidence

- F1 PASS: `app.rs:367–381,1497–1508,1524–1530,1587–1610` owns background
  input through dismissal release; frozen targets at `887–895,950–969`;
  modal confirmation at `1302–1350`. Production `update_frame` regression at
  `2244–2303` covers outside High press/release, Tab/Enter and explicit confirm.
- F2 PASS: `renderer.rs:19–83` shares actual-window surface/selector checks;
  `110–129,151–188` distinguishes exhaustion/error and fails closed on unknown
  output state. Save: `app.rs:1265–1290`; explicit recovery:
  `startup.rs:187–194`.
- F5 PASS: `app.rs:793–810` checks viewport boundaries independently of other
  popups. Production-frame regression: `2351–2472`.
- F6 PASS: `app.rs:530–549,1490–1494,1612–1631` handles Cancel/close before
  batch advancement; `controller.rs:329–381` preserves completed writes and
  performs one terminal refilter. Production regression: `app.rs:2307–2348`.
- Compile correlation PASS: `candidate-identity.ps1:68–86` and
  `compile-candidate-installer.ps1:7–29` bind exact package argv, script bytes,
  compiler and provenance. Negative contracts: `test-evidence-contracts.ps1:67–74`.
- Warning retention PASS: `controller.rs:314–317,346–351,401–409` separates
  mutation failures from scan warnings; actual combo regression at
  `app.rs:2439–2472`.

Reviewer independently executed 24 negative evidence contracts and
`Assert-PackageIdentity` against `scoped-final2-candidate`. EXE, ZIP and installer
hashes match tracked evidence. Restart records bind the same EXE hash, exact-ID
starts, missing-ID refusal and explicit temporary WARP recovery.

## Low finding and limitations

The implementation report referenced three nonexistent `scoped-final2-` Rust
logs. Actual retained files use `scoped-final-{tests,clippy,release}.log`;
controller corrected the report paths and explained that naming reuse.

Reviewer could not rerun Rust tests because its shell lacked Cargo on PATH.
Retained logs showed 58 library and 32 binary tests passed; this is not an
independent rerun by that reviewer. Controller subsequently reran
`cargo test --locked --all-targets` at `32f2a8c` with the installed Cargo added
to process PATH: 58 library + 32 binary passed, one existing manual diagnostic
ignored, exit 0. Log: `artifacts/scoped-controller-tests.log`. No product-source
changes accompanied this rerun.

Frozen-target Ctrl+A/arrows/filter/scroll/launch-location coverage still partly
uses component frames, not full `update_frame`. No actual Settings Save-success
then restart end-to-end proof or injected real DXGI enumeration failure. No
independent rebuild proving reproducible source-to-retained-EXE correspondence.

Windows 10/clean Windows, installer lifecycle, multiple physical GPUs/live
routing, manual DPI/input, actual presentation/first-interactive/search latency,
cold-cache distribution and genuine driver failure remain unpassed. No merge,
tag, publish, draft release or external-environment authorization follows.
