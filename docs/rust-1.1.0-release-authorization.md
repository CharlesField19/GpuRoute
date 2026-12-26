# GpuRoute 1.1.0 publication authorization

The user was informed that local automated checks passed while clean Windows
10/11 compatibility, installation/upgrade/uninstall, multiple physical GPUs/live
routing, manual DPI/input, actual presentation latency, cold-cache distribution
and genuine driver failure remained unverified. After asking about the required
time (estimated one to two working days with available test environments), the
user explicitly instructed: **“直接发布”**.

This authorizes public v1.1.0 publication despite those gaps and supersedes the
earlier requirement to wait for every gate. It is not full acceptance and does
not certify unperformed tests. Public release notes disclose the limitations.

Publication uses the reviewed rewrite branch and existing exact-build assets;
no merge into main, replacement of v1.0.3, installation execution, VM access or
production GPU preference/configuration writes are included.

Product source: `32f2a8c`. Subsequent release commit changes documentation only.
Final prepublication tests: 58 library + 32 binary passed, one existing manual
diagnostic ignored (`artifacts/release-final-tests.log`). Lightweight integrity
checks also passed format, strict Clippy, PE version/size and complete staged /
standalone / ZIP / installer identity and compile provenance
(`artifacts/release-integrity-check.log`).

Reviewed EXE SHA256:
`D6655189590DF52BF85255A7719D1C92CB3401501701C6A1925CBCEFE6E7222A`.
All external gate statuses remain in `rust-1.1.0-evidence.json` unchanged.
